//! The pipeline: one utterance in, one reply out.
//!
//! 1. An open question goes back to the skill that asked it (a cancel word ends it, in any skill).
//! 2. Grammar: the skills' own patterns, exact and free of any model.
//! 3. Classifier: the trained network names an act, and the skill that declared the act runs.
//! 4. Otherwise the reply is [`ReplyKind::Unhandled`] and the app may ask its language model.
//!
//! A skill can decline at every step by returning `None`; the next candidate is then tried.

mod again;
mod back;
mod correct;
mod refused;
mod request;
mod target;

use crate::entry::{Entry, EntryKind};
use crate::host::Host;
use crate::lang::{LangPack, Messages};
use crate::reply::{Reply, ReplyKind};
use crate::sequence::Moved;
use crate::skill::{Cx, Manifest, Pattern, Skill, SkillError, SkillLanguage, Slots, StepInUse};
use crate::steps::StepStore;
use crate::store::{RecordingStore, Store};
use crate::text::{Token, Utterance};
use crate::time::next_occurrence;
use crate::undo::{StepId, Steps};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use regex::Regex;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub struct Prediction {
    pub label: String,
    pub p: f32,
}

/// What the network is told about the conversation so far.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct ConversationContext {
    /// The acts of the last two turns (labels of the network), newest first.
    pub last: String,
    pub last2: String,
    /// What a skill is waiting for: `("slot", "time")`, `("choice", "")`, `("confirm", "")`; empty when nothing is asked.
    pub expect: String,
    pub slot: String,
    /// 1 when the last turn is more than two minutes old.
    pub age: i32,
}

/// The trained network, seen from the engine: text in, acts out, most likely first.
pub trait Classifier: Send + Sync {
    fn classify(&self, text: &str, lang: &str) -> Vec<Prediction>;

    /// Same, with the conversation so far. A classifier that cannot use it ignores it.
    fn classify_with(&self, text: &str, lang: &str, _context: &ConversationContext) -> Vec<Prediction> {
        self.classify(text, lang)
    }
}

/// Grammar only. Used until a network is plugged in, and in tests of the grammar itself.
pub struct NoClassifier;

impl Classifier for NoClassifier {
    fn classify(&self, _text: &str, _lang: &str) -> Vec<Prediction> {
        Vec::new()
    }
}

struct Loaded {
    patterns: Vec<Pattern>,
    messages: Messages,
    words: HashMap<String, Vec<String>>,
    expressions: HashMap<String, Regex>,
    rewrites: Vec<(Regex, String)>,
    tables: HashMap<String, HashMap<String, String>>,
}

struct Registered {
    skill: Box<dyn Skill>,
    manifest: Manifest,
    langs: HashMap<String, Loaded>,
}

struct Pending {
    skill: usize,
    intent: String,
    state: serde_json::Value,
    at_ms: i64,
}

pub struct Engine {
    langs: HashMap<String, Arc<LangPack>>,
    skills: Vec<Registered>,
    host: Arc<dyn Host>,
    store: Arc<dyn Store>,
    classifier: Box<dyn Classifier>,
    pending: Option<Pending>,
    /// The action being carried out was already confirmed by the user (`execute` with `confirmed`).
    confirmed: bool,
    /// The first of two requests in one sentence is being answered (see [`Cx::more_follows`]).
    first_half: bool,
    /// The full keys of what it was confirmed for (`execute_checked`).
    target: Option<Vec<String>>,
    /// What the last requests changed: "rückgängig" takes the latest one back.
    steps: Steps,
    /// The request being carried out ([`Engine::within`]). Without one every call is a request of its own.
    step: Option<StepId>,
    /// The core's own notes and lists, once the host has opened them.
    workspace: Option<Arc<dyn StepStore>>,
    /// When the conversation began: "undo" never reaches back further.
    began_ms: i64,
    /// The acts of the last turns (newest first), the last answer and the last request, for context and for "say that again".
    history: Vec<String>,
    last_reply: Option<String>,
    last_request: Option<(String, String)>,
    /// The last request, as long as "nein, um 8" can correct it.
    correctable: Option<correct::Correctable>,
    last_turn_ms: i64,
    memory: HashMap<String, (String, i64)>,
    ids: u64,
    /// Below this the classifier's answer is not acted on.
    pub cutoff: f32,
    /// How long a change can be taken back.
    pub undo_ttl_ms: i64,
    /// How long a question waits for its answer.
    pub question_ttl_ms: i64,
}

impl Engine {
    pub fn new(host: Arc<dyn Host>, store: Arc<dyn Store>) -> Self {
        let langs = LangPack::builtin().into_iter().map(|p| (p.code.clone(), Arc::new(p))).collect();
        Self { langs, skills: Vec::new(), host, store, classifier: Box::new(NoClassifier), pending: None, confirmed: false, first_half: false, target: None, steps: Steps::default(), step: None, workspace: None, began_ms: 0, history: Vec::new(), last_reply: None, last_request: None, correctable: None, last_turn_ms: 0, memory: HashMap::new(), ids: 0, cutoff: 0.60, question_ttl_ms: 120_000, undo_ttl_ms: 600_000 }
    }

    pub fn add_language(&mut self, pack: LangPack) {
        self.langs.insert(pack.code.clone(), Arc::new(pack));
    }

    pub fn set_classifier(&mut self, classifier: Box<dyn Classifier>) {
        self.classifier = classifier;
    }

    pub fn store(&self) -> &dyn Store {
        self.store.as_ref()
    }

    /// The turn's clock: the host's time in milliseconds and its IANA time zone. One clock per turn, so a planner prompt
    /// and the validation of its answer resolve "tomorrow" against the same instant.
    pub fn turn_clock(&self) -> (i64, String) {
        (self.host.now_ms(), self.host.zone())
    }

    fn phone_zone(&self) -> TimeZone {
        TimeZone::get(&self.host.zone()).unwrap_or(TimeZone::UTC)
    }

    pub fn has_question(&self) -> bool {
        self.pending.is_some()
    }

    /// The user dismissed the question the core was waiting on (a button, a swipe, a cancel in the app): it is dropped.
    /// Only the question goes. Entries that exist (timers, reminders, lists) stay as they are, and nothing is created
    /// from the half-finished request. Returns whether a question was open.
    pub fn cancel_question(&mut self) -> bool {
        self.pending.take().is_some()
    }

    /// Adds a skill. Its manifest and every language file are checked now, so a broken skill never reaches a user.
    pub fn register(&mut self, skill: Box<dyn Skill>) -> Result<(), SkillError> {
        let manifest: Manifest = toml::from_str(skill.manifest()).map_err(|e| SkillError::Manifest(e.to_string()))?;
        let mut langs = HashMap::new();
        for code in self.langs.keys() {
            let Some(source) = skill.language(code) else { continue };
            let parsed: SkillLanguage = toml::from_str(source).map_err(|e| SkillError::Language { skill: manifest.id.clone(), code: code.clone(), error: e.to_string() })?;
            let mut patterns = Vec::new();
            for p in parsed.patterns {
                if !manifest.intents.iter().any(|i| i.id == p.intent) {
                    return Err(SkillError::UnknownIntent { skill: manifest.id.clone(), intent: p.intent });
                }
                let re = Regex::new(&p.re).map_err(|e| SkillError::Pattern { skill: manifest.id.clone(), code: code.clone(), re: p.re.clone(), error: e.to_string() })?;
                patterns.push(Pattern { intent: p.intent, re });
            }
            let mut expressions = HashMap::new();
            for (name, source) in parsed.expressions {
                let re = Regex::new(&source).map_err(|e| SkillError::Pattern { skill: manifest.id.clone(), code: code.clone(), re: source.clone(), error: e.to_string() })?;
                expressions.insert(name, re);
            }
            let mut rewrites = Vec::new();
            for r in parsed.rewrites {
                let re = Regex::new(&r.re).map_err(|e| SkillError::Pattern { skill: manifest.id.clone(), code: code.clone(), re: r.re.clone(), error: e.to_string() })?;
                rewrites.push((re, r.to));
            }
            langs.insert(code.clone(), Loaded { patterns, messages: parsed.messages, words: parsed.words, expressions, rewrites, tables: parsed.tables });
        }
        self.skills.push(Registered { skill, manifest, langs });
        self.skills.sort_by_key(|r| -r.manifest.priority);
        Ok(())
    }

    /// The actions the host can carry out now (`actions::registry`, intersected with `Host::has`): the tools on offer.
    pub fn available_actions(&self) -> Vec<&'static crate::actions::Action> {
        crate::actions::registry().available(self.host.profile(), |c| self.has(c))
    }

    /// The local network's most likely reading of `text`, with the conversation as context: what the router judges a
    /// request by.
    pub fn read(&self, text: &str, code: &str) -> Option<Prediction> {
        self.ranking(text, code).into_iter().next()
    }

    /// Every function the network considers for `text`, most likely first.
    pub fn ranking(&self, text: &str, code: &str) -> Vec<Prediction> {
        let Some(lang) = self.langs.get(code) else { return Vec::new() };
        let utt = Utterance::new(text, lang);
        let context = self.context(self.host.now_ms());
        self.classifier.classify_with(&utt.raw, &lang.code, &context)
    }

    /// Carries out one checked action (a tool call) with the core skill the registry names. Nothing is read again: the
    /// values are the checked ones. `confirmed`: the user already confirmed this action, so the skill does not ask
    /// again. While a question of the core is open, nothing happens (`Unhandled`). An action of the host is not run
    /// here (`Unhandled`): the frontend carries it out.
    pub fn execute(&mut self, action: &str, args: &serde_json::Map<String, serde_json::Value>, code: &str, confirmed: bool) -> Reply {
        let lang = self.langs.get(code).or_else(|| self.langs.get("en")).cloned();
        let unhandled = |text: String| {
            let mut r = Reply::new(ReplyKind::Unhandled, text);
            r.skill = "core".into();
            r
        };
        let Some(lang) = lang else { return unhandled(String::new()) };
        let nothing = || unhandled(lang.messages.get("not_understood", &[]));
        let Some(def) = crate::actions::registry().get(action) else { return nothing() };
        if self.pending.is_some() || !def.need.iter().all(|c| self.has(*c)) {
            return nothing();
        }
        let reply = match def.skill() {
            Some(skill_id) => {
                let Some(index) = self.skills.iter().position(|r| r.manifest.id == skill_id) else { return nothing() };
                let empty = Utterance::new("", &lang);
                self.confirmed = confirmed;
                let reply = self.run_with(index, action, &empty, Slots::default(), &lang, serde_json::Value::Null, |skill, cx| skill.act(action, &crate::actions::Args(args), cx));
                self.confirmed = false;
                reply
            }
            // the engine's own actions
            None if def.exec == "core" => match action {
                "entry.undo" => {
                    let mut r = self.take_back(&lang, self.host.now_ms());
                    r.skill = "core".into();
                    r.intent = "undo".into();
                    Some(r)
                }
                _ => None,
            },
            None => None,
        };
        let Some(reply) = reply else { return nothing() };
        // the act counts as context; the reply is data for the model, so it is not what was said last
        if reply.kind != ReplyKind::Unhandled && reply.skill != "core" {
            self.remember_act(&reply);
        }
        reply
    }

    fn remember_act(&mut self, reply: &Reply) {
        let act = self.skills.iter().find(|r| r.manifest.id == reply.skill).and_then(|r| r.manifest.intents.iter().find(|i| i.id == reply.intent)).and_then(|i| i.acts.first().cloned()).unwrap_or_default();
        self.history.insert(0, act);
        self.history.truncate(2);
        self.last_turn_ms = self.host.now_ms();
    }

    fn context(&self, now_ms: i64) -> ConversationContext {
        let (expect, slot) = match self.pending.as_ref().map(|p| p.intent.as_str()) {
            None => ("", ""),
            Some(i) if i.ends_with(".time") => ("slot", "time"),
            Some(i) if i.ends_with(".duration") => ("slot", "duration"),
            Some(i) if i.ends_with(".confirm") => ("confirm", ""),
            Some(i) if i.ends_with(".which") => ("choice", ""),
            Some(_) => ("slot", "title"),
        };
        ConversationContext { last: self.history.first().cloned().unwrap_or_default(), last2: self.history.get(1).cloned().unwrap_or_default(), expect: expect.into(), slot: slot.into(), age: i32::from(self.last_turn_ms > 0 && now_ms - self.last_turn_ms > 120_000) }
    }

    fn answer(&mut self, text: &str, code: &str) -> Reply {
        let Some(lang) = self.langs.get(code).or_else(|| self.langs.get("en")).cloned() else {
            return Reply::new(ReplyKind::Unhandled, "");
        };
        let utt = Utterance::new(text, &lang);
        let unhandled = || {
            let mut r = Reply::new(ReplyKind::Unhandled, lang.messages.get("not_understood", &[]));
            r.skill = "core".into();
            r
        };
        // a sentence made only of filler words ("Halt") may still be a way of backing out: only truly empty text is nothing
        if utt.is_empty() && Utterance::words(text).is_empty() {
            return unhandled();
        }
        let now_ms = self.host.now_ms();
        let raw_words = {
            let w = Utterance::words(text);
            w.join(" ")
        };
        // 0. taking the last change back works everywhere, also in the middle of a question
        if lang.dialog.is_undo(&raw_words) || lang.dialog.is_undo(&utt.norm) {
            self.pending = None;
            let mut r = self.take_back(&lang, now_ms);
            r.skill = "core".into();
            r.intent = "undo".into();
            return r;
        }
        // 1. an open question
        // "um 7, nein, um 8" is "um 8" from here on
        let heard = utt;
        let utt = self.meant(&heard, &lang).unwrap_or_else(|| heard.clone());
        let matches = self.grammar(&utt, &lang);
        let mut afresh = false;
        if let Some(p) = self.pending.take() {
            if now_ms - p.at_ms <= self.question_ttl_ms {
                // "doch nicht" cancels, although "doch" is a filler that the utterance dropped
                // a plain "no" answers a yes/no or a "anything else?" for the skill; for every other question it backs out
                let skill_answers_no = p.intent.ends_with(".more") || p.intent.ends_with(".confirm") || p.intent.ends_with(".name");
                let words = Utterance::words(text);
                // the skill's own answer to its question wins over a cancel word ("egal" = "no name" for a timer's name,
                // "nein danke" = "nothing more" after "Noch etwas?")
                let skill_answer = self.skills[p.skill].langs.get(&lang.code).and_then(|l| l.words.get("no_name")).is_some_and(|list| p.intent.ends_with(".name") && list.contains(&words.join(" ")))
                    || (p.intent.ends_with(".more") && lang.dialog.is_done(&words.join(" ")));
                if !skill_answer && (lang.dialog.cancels(&words) || lang.dialog.is_cancel(&utt.norm) || (!skill_answers_no && lang.dialog.only_no(&words))) {
                    let mut r = Reply::done(lang.messages.get("cancelled", &[]));
                    r.skill = "core".into();
                    r.intent = "cancel".into();
                    return r;
                }
                // a whole new request ends the question: "Welche Erinnerungen habe ich?" while a time is asked for.
                // Not the skill's own intent the question belongs to, and only if that skill takes it.
                let base = p.intent.split('.').next().unwrap_or_default().to_string();
                let new_requests: Vec<(usize, String, Slots)> = matches.iter().filter(|(i, n, _)| self.interrupts(*i, n) && !(*i == p.skill && *n == base)).cloned().collect();
                for (index, intent, slots) in new_requests {
                    if let Some(r) = self.run(index, &intent, &utt, slots, &lang, serde_json::Value::Null) {
                        return r;
                    }
                }
                // "Nein, stell einen Timer" is a "no" for the question, whatever follows
                let answer = if lang.dialog.only_no(&words[..1]) { &heard } else { &utt };
                if self.is_new_request(&p, answer, &lang) {
                    afresh = true;
                } else if let Some(r) = self.run(p.skill, &p.intent, answer, Slots::default(), &lang, p.state) {
                    return r;
                }
            }
        }
        // two requests in one sentence: "Füge Käse hinzu und entferne Eier"
        if let Some(r) = self.split(&utt, &lang, text, code) {
            return r;
        }
        // 2. grammar
        for (index, intent, slots) in &matches {
            if let Some(r) = self.run(*index, intent, &utt, slots.clone(), &lang, serde_json::Value::Null) {
                return r;
            }
        }
        for (index, intent, slots) in matches {
            if let Some(r) = self.run_with(index, &intent, &utt, slots, &lang, serde_json::Value::Null, |skill, cx| skill.guess(&intent, cx)) {
                return r;
            }
        }
        // 3. the classifier
        // told of the request before, it takes "Wie wird das Wetter morgen um 8?" for one more alarm
        let context = if afresh { ConversationContext::default() } else { self.context(now_ms) };
        for prediction in self.classifier.classify_with(&utt.raw, &lang.code, &context).into_iter().take(1) {
            if prediction.p < self.cutoff {
                break;
            }
            let target = self.skills.iter().enumerate().find_map(|(i, r)| r.manifest.intents.iter().find(|n| n.acts.contains(&prediction.label)).map(|n| (i, n.id.clone())));
            if let Some((index, intent)) = target {
                if let Some(r) = self.run(index, &intent, &utt, Slots::default(), &lang, serde_json::Value::Null) {
                    return r;
                }
            } else if let Some(r) = refused::answer(&prediction.label, &utt, &lang) {
                // "Ruf Anna nicht an" never reaches the app, which would call
                return r;
            }
        }
        unhandled()
    }

    /// Every skill's first matching pattern, in priority order.
    fn grammar(&self, utt: &Utterance, lang: &LangPack) -> Vec<(usize, String, Slots)> {
        let mut matches = Vec::new();
        for (index, reg) in self.skills.iter().enumerate() {
            let Some(loaded) = reg.langs.get(&lang.code) else { continue };
            for pattern in &loaded.patterns {
                if let Some(caps) = pattern.re.captures(&utt.norm) {
                    let slots = pattern.re.capture_names().flatten().filter_map(|name| caps.name(name).map(|m| (name.to_string(), utt.token_range(m.range())))).collect();
                    matches.push((index, pattern.intent.clone(), Slots(slots)));
                    break;
                }
            }
        }
        matches
    }

    fn interrupts(&self, index: usize, intent: &str) -> bool {
        self.skills[index].manifest.intents.iter().find(|n| n.id == intent).is_none_or(|n| n.interrupts)
    }

    /// What a part of a sentence asks for: the first pattern that matches, or the classifier when it is sure.
    fn intent_of(&self, utt: &Utterance, lang: &LangPack, classifier_too: bool) -> Option<(usize, String)> {
        if let Some((i, n, _)) = self.grammar(utt, lang).into_iter().next() {
            return Some((i, n));
        }
        if !classifier_too {
            return None;
        }
        let p = self.classifier.classify(&utt.raw, &lang.code).into_iter().next().filter(|p| p.p >= self.cutoff)?;
        self.skills.iter().enumerate().find_map(|(i, r)| r.manifest.intents.iter().find(|n| n.acts.contains(&p.label)).map(|n| (i, n.id.clone())))
    }

    /// Whether what stands behind the joiner `at`, up to the end or another joiner, only completes the request `first` before it
    /// ([`Intent::completes`]). Not when that one is `whole` already, or may be for another skill: "Lösch den Timer".
    fn completes(&self, tokens: &[Token], at: usize, first: &(usize, String), lang: &LangPack) -> bool {
        let intent = |part: &[Token]| {
            let part: Vec<&str> = part.iter().map(|t| t.orig.as_str()).collect();
            self.intent_of(&Utterance::new(&part.join(" "), lang), lang, false)
        };
        let before = Utterance::new(&tokens[..at].iter().map(|t| t.orig.as_str()).collect::<Vec<_>>().join(" "), lang);
        let whole = self.skills[first.0].langs.get(&lang.code).and_then(|l| l.expressions.get("whole")).is_some_and(|re| re.is_match(&before.norm));
        if whole || self.grammar(&before, lang).iter().any(|(skill, ..)| *skill != first.0) {
            return false;
        }
        let completing = |(skill, name): (usize, String)| skill == first.0 && self.skills[skill].manifest.intents.iter().any(|i| i.id == name && i.completes);
        let mut ends = (at + 2..=tokens.len()).filter(|&end| tokens.get(end).is_none_or(|t| lang.dialog.joiners.contains(&t.norm)));
        ends.any(|end| intent(&tokens[at + 1..end]).is_some_and(completing) && intent(&tokens[..end]).as_ref() == Some(first))
    }

    /// Two requests joined by "und": each half is asked on its own when the second half is a request by its own
    /// patterns and the first half means something else ("Hake Milch ab und lösche Brot"). "Eier und Butter" stays one.
    fn split(&mut self, utt: &Utterance, lang: &LangPack, text: &str, code: &str) -> Option<Reply> {
        let joiners = &lang.dialog.joiners;
        for at in 1..utt.len().saturating_sub(1) {
            if !joiners.contains(&utt.tokens[at].norm) {
                continue;
            }
            let left: Vec<&str> = utt.tokens[..at].iter().map(|t| t.orig.as_str()).collect();
            let right: Vec<&str> = utt.tokens[at + 1..].iter().map(|t| t.orig.as_str()).collect();
            if left.len() < 2 || right.len() < 2 {
                continue;
            }
            let (left, right) = (left.join(" "), right.join(" "));
            let Some(second) = self.intent_of(&Utterance::new(&right, lang), lang, false) else { continue };
            let Some(first) = self.intent_of(&Utterance::new(&left, lang), lang, true) else { continue };
            if first == second || self.completes(&utt.tokens, at, &first, lang) {
                continue;
            }
            let _ = text;
            // the first half alone is not a whole request ("Let me know in an hour" … "and a half"): the sentence is one
            let outer = std::mem::replace(&mut self.first_half, true);
            let a = self.answer(&left, code);
            self.first_half = outer;
            if a.kind == ReplyKind::Question || a.kind == ReplyKind::Unhandled {
                self.pending = None;
                return None;
            }
            let b = self.answer(&right, code);
            let mut both = Reply::new(if a.kind == ReplyKind::Failed { ReplyKind::Failed } else { b.kind }, format!("{} {}", a.text, b.text));
            both.card = b.card.or(a.card);
            both.skill = b.skill;
            both.intent = b.intent;
            return Some(both);
        }
        None
    }

    fn run(&mut self, index: usize, intent: &str, utt: &Utterance, slots: Slots, lang: &LangPack, state: serde_json::Value) -> Option<Reply> {
        self.run_with(index, intent, utt, slots, lang, state, |skill, cx| skill.handle(intent, cx))
    }

    /// Runs `call` against skill `index` with the context of one turn: the store is recorded for "undo", a question the
    /// skill asks is parked, and the reply is stamped with the skill and `intent`.
    #[allow(clippy::too_many_arguments)]
    fn run_with(&mut self, index: usize, intent: &str, utt: &Utterance, slots: Slots, lang: &LangPack, state: serde_json::Value, call: impl FnOnce(&dyn Skill, &mut Cx) -> Option<Reply>) -> Option<Reply> {
        let step = self.step.unwrap_or_else(|| self.steps.begin());
        self.renew(step);
        let reg = &self.skills[index];
        let loaded = reg.langs.get(&lang.code)?;
        let now_ms = self.host.now_ms();
        let now = Timestamp::from_millisecond(now_ms).unwrap_or(Timestamp::UNIX_EPOCH).to_zoned(self.phone_zone());
        let recording = RecordingStore::new(self.store.as_ref());
        let workspace = self.workspace.clone();
        let in_use = workspace.as_deref().map(|store| StepInUse::new(store, self.steps.open(step)));
        let mut cx = Cx { utt, slots, lang, messages: &loaded.messages, words: &loaded.words, expressions: &loaded.expressions, rewrites: &loaded.rewrites, tables: &loaded.tables, memory: &mut self.memory, skill_id: &reg.manifest.id, host: self.host.as_ref(), store: &recording, now, state, ask: None, ids: &mut self.ids, restore: Vec::new(), lasting: Vec::new(), confirmed: self.confirmed, first_half: self.first_half, target: self.target.as_deref(), workspace: in_use };
        let handled = call(reg.skill.as_ref(), &mut cx);
        let asked = cx.ask.take();
        let restore = std::mem::take(&mut cx.restore);
        let lasting = std::mem::take(&mut cx.lasting);
        let written = cx.workspace.take().and_then(StepInUse::written);
        drop(cx);
        let journal = recording.into_journal();
        let skill_id = reg.manifest.id.clone();
        // what is in the workspace stays there, whatever the skill says
        if let (Some(store), Some(id)) = (&workspace, written) {
            self.steps.opened(step, id.clone());
            if store.has_changed(&id) {
                self.steps.wrote(step, now_ms, id);
            }
        }
        if handled.is_some() {
            self.steps.add(step, now_ms, journal, restore, lasting);
            self.record(step);
        }
        if self.step.is_none() {
            self.end_step(step);
        }
        let mut reply = handled?;
        reply.skill = skill_id;
        reply.intent = intent.to_string();
        if let Some(question) = asked {
            reply.kind = ReplyKind::Question;
            let skill = self.skills.iter().position(|r| r.manifest.id == question.skill).unwrap_or(index);
            self.pending = Some(Pending { skill, intent: question.intent, state: question.state, at_ms: now_ms });
        }
        Some(reply)
    }

    /// The app has rung a reminder itself (its own scheduler re-plans repeats and marks it done). The core only
    /// remembers which one it was, so "remind me again in ten minutes" means that one.
    pub fn rang(&mut self, id: &str) {
        self.memory.insert("reminder.fired".into(), (id.to_string(), self.host.now_ms()));
    }

    /// The app reports that a reminder or timer went off. A repeating entry is planned again and a timer sequence goes on;
    /// the others are finished.
    pub fn fired(&mut self, id: &str) {
        let Some(mut entry) = self.store.get(id) else { return };
        if entry.sequence.is_some() {
            return self.sequence_fired(entry);
        }
        let now = Timestamp::from_millisecond(self.host.now_ms()).unwrap_or(Timestamp::UNIX_EPOCH);
        // An entry does not carry its wished time of day yet, so that of `due` counts. It rang, so its time is over, whatever
        // the clock says now.
        let next = entry.due_at.and_then(|d| Timestamp::from_millisecond(d).ok()).and_then(|due| next_occurrence(due, "", &entry.repeat, &entry.zone, &self.phone_zone(), now.max(due)));
        if entry.kind == EntryKind::Reminder {
            self.memory.insert("reminder.fired".into(), (id.to_string(), self.host.now_ms()));
        }
        match next {
            Some(at) => {
                entry.due_at = Some(at.as_millisecond());
                entry.pending = true;
                // nobody listens here, so a refusal is passed over on purpose: the entry stays open, and the app plans
                // its open entries again at the next start
                let _ = self.host.schedule(&entry);
            }
            None => entry.pending = false,
        }
        if entry.kind == EntryKind::Timer && !entry.pending {
            self.store.delete(id);
        } else {
            self.store.put(entry);
        }
    }

    fn sequence_fired(&self, mut entry: Entry) {
        // it rang, so its time has come, whatever the clock says now
        let now = entry.due_at.map_or(self.host.now_ms(), |due| due.max(self.host.now_ms()));
        match entry.catch_up(now) {
            Moved::Not => {}
            Moved::Ended => {
                self.store.delete(&entry.id);
            }
            Moved::Waits => self.store.put(entry),
            Moved::Step => {
                self.store.put(entry.clone());
                // as for a repeating reminder: nobody listens here
                let _ = self.host.schedule(&entry);
            }
        }
    }

    /// Languages the engine can be spoken to in.
    pub fn languages(&self) -> Vec<String> {
        let mut codes: Vec<String> = self.langs.keys().cloned().collect();
        codes.sort();
        codes
    }
}
