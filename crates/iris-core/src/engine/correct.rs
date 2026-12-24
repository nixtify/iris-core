//! A request that corrects itself ("um 7, nein, um 8"), and one that is corrected right afterwards ("Nein, lieber um 8").

use super::back::in_words;
use super::Engine;
use crate::correction::{self, Correction, Requests};
use crate::lang::LangPack;
use crate::reply::{Reply, ReplyKind};
use crate::text::Utterance;
use crate::skill::Slots;
use crate::undo::StepId;
use std::sync::Arc;

/// The last request whose time can still be corrected.
pub(super) struct Correctable {
    /// The request, and what answered the questions about it.
    said: Vec<String>,
    code: String,
    /// What it did.
    step: StepId,
    at_ms: i64,
    /// The open question is what a correction of it meant.
    asked: bool,
}

struct Known<'a> {
    engine: &'a Engine,
    lang: &'a LangPack,
}

impl Requests for Known<'_> {
    fn same(&self, a: &str, b: &str) -> bool {
        let asks = |words: &str| self.engine.intent_of(&Utterance::new(words, self.lang), self.lang, false);
        asks(a).is_some_and(|a| Some(a) == asks(b))
    }

    fn is_request(&self, words: &str) -> bool {
        let asks = self.engine.intent_of(&Utterance::new(words, self.lang), self.lang, false);
        asks.is_some_and(|(skill, _)| self.engine.skills[skill].manifest.corrections)
    }
}

impl Engine {
    /// `utt` as it is meant when it corrects itself, `None` when it does not. Only for the skills that take corrections.
    pub(super) fn meant(&self, utt: &Utterance, lang: &LangPack) -> Option<Utterance> {
        match correction::read(utt, lang, &Known { engine: self, lang })? {
            Correction::Unclear => {
                let mut unclear = utt.clone();
                unclear.correction_unclear = true;
                Some(unclear)
            },
            Correction::Meant(tokens) => {
                let meant = Utterance::new(&correction::sentence(&tokens), lang);
                let skill = self.intent_of(&meant, lang, true).map(|(skill, _)| skill).or(self.pending.as_ref().map(|p| p.skill))?;
                self.skills[skill].manifest.corrections.then_some(meant)
            }
        }
    }

    /// Remembers a request that was just carried out in `step`, so that the next sentence can correct it. `goes_on`: it
    /// answered a question about the one before.
    pub(super) fn can_be_corrected(&mut self, text: &str, code: &str, step: StepId, reply: &Reply, goes_on: bool) {
        let before = self.correctable.take().filter(|_| goes_on);
        if self.skills.iter().any(|r| r.manifest.id == reply.skill && r.manifest.corrections) {
            let mut said = before.map(|b| b.said).unwrap_or_default();
            said.push(text.to_string());
            self.correctable = Some(Correctable { said, code: code.to_string(), step, at_ms: self.host.now_ms(), asked: false });
        }
    }

    /// "Nein, lieber um 8" right after a request: what it did is taken back, and it is carried out with the new time.
    /// `None` when `text` corrects nothing.
    pub(super) fn correct_last(&mut self, text: &str, code: &str) -> Option<Reply> {
        let last = self.correctable.as_ref().filter(|last| last.code == code && self.host.now_ms() - last.at_ms <= self.question_ttl_ms)?;
        // "Lösche den Wecker um 7", "Den um 7 löschen?", "Nein, um 8": every other question gets this as its answer
        if self.steps.overtaken(last.step) || self.pending.as_ref().is_some_and(|p| !last.asked && !p.intent.ends_with(".confirm")) {
            return None;
        }
        let lang: Arc<LangPack> = self.langs.get(code)?.clone();
        let utt = Utterance::new(text, &lang);
        let mut said = last.said.clone();
        let (at, meant) = said.iter().enumerate().rev().find_map(|(i, before)| Some((i, correction::afterwards(&Utterance::new(before, &lang), &utt, &lang)?)))?;
        said[at] = correction::sentence(&meant);
        let did = self.steps.get(last.step).map(|did| did.id());
        // the step before a new conversation is out of reach: with the new one there would be two
        if did.is_some() && self.steps.latest(self.began_ms, None).map(|latest| latest.id()) != did {
            return None;
        }
        self.pending = None;

        let step = self.begin_step();
        let as_it_was = self.store.all(None);
        let taken_back = did.map(|_| self.within(step, |engine| engine.take_back(&lang, engine.host.now_ms())));
        if let Some(refused) = taken_back.as_ref().filter(|r| r.kind == ReplyKind::Failed && r.error != Some("cannot_undo")) {
            let mut r = refused.clone();
            r.skill = "core".into();
            r.intent = "undo".into();
            self.end_step(step);
            return Some(r);
        }
        let last = self.correctable.take()?;
        let without = self.store.all(None);
        let mut reply = None;
        for (i, text) in said.iter().enumerate() {
            let answer = self.within(step, |engine| engine.answer(text, code));
            self.can_be_corrected(text, code, step, &answer, i > 0);
            let asks = answer.kind == ReplyKind::Question;
            reply = Some(answer);
            if !asks {
                break;
            }
        }
        let mut reply = reply?;
        if let Some(taken) = taken_back {
            let stands = reply.kind == ReplyKind::Done && (self.store.all(None) != without || self.steps.is_lasting(step));
            if !stands && as_it_was != without {
                let step = self.go_back_to(&as_it_was, &without, step);
                return Some(self.not_corrected(Correctable { step, at_ms: self.host.now_ms(), asked: true, ..last }, reply, &lang));
            }
            let stays = taken.data.as_ref().and_then(|d| d["not_undone"].as_array()).filter(|facts| !facts.is_empty());
            if let Some(facts) = stays {
                reply.text = format!("{} {}", reply.text, still_there(&lang, facts));
            }
        }
        self.end_step(step);
        if reply.kind != ReplyKind::Unhandled {
            self.last_reply = Some(reply.text.clone());
            self.remember_act(&reply);
            self.last_request = (said.len() == 1 && reply.kind != ReplyKind::Question).then(|| (said[0].clone(), code.to_string()));
        }
        Some(reply)
    }

    /// The answer to a correction that has set nothing, so that `last` is as it was: why (`reply`), or else the question what
    /// is meant. It can be corrected once more.
    fn not_corrected(&mut self, last: Correctable, reply: Reply, lang: &Arc<LangPack>) -> Reply {
        self.pending = None;
        let request = last.said[0].clone();
        self.correctable = Some(last);
        let reply = if reply.kind == ReplyKind::Failed {
            Reply { text: format!("{} {}", reply.text, lang.messages.get("correction_kept", &[])), ..reply }
        } else {
            let mut unclear = Utterance::new(&request, lang);
            unclear.correction_unclear = true;
            let asked = self.intent_of(&unclear, lang, true).and_then(|(skill, intent)| self.run(skill, &intent, &unclear, Slots::default(), lang, serde_json::Value::Null));
            asked.unwrap_or_else(|| Reply::failed(lang.messages.get("correction_unclear", &[])))
        };
        self.last_reply = Some(reply.text.clone());
        reply
    }
}

/// "Von vorhin bleibt aber: der Wecker um 7:00 Uhr."
fn still_there(lang: &LangPack, facts: &[serde_json::Value]) -> String {
    let what = in_words(lang, facts);
    let time = facts[0]["time"].as_str().filter(|_| facts.len() == 1).and_then(|t| t.split_once(':')).and_then(|(h, m)| Some((h.parse::<u8>().ok()?, m)));
    match time {
        Some((h, mm)) => {
            let time = lang.format.clock.replace("{h}", &h.to_string()).replace("{mm}", mm);
            lang.messages.get("correction_stays_at", &[("what", &what), ("time", &time)])
        }
        None => lang.messages.get("correction_stays", &[("what", &what)]),
    }
}
