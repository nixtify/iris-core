//! "Wann?", "Wie wird das Wetter morgen?": a sentence said while a question is open that is a request of its own. The
//! patterns of the skills recognise theirs; what the app or the online model answers only the network knows.

use super::{Engine, Pending};
use crate::labels;
use crate::lang::LangPack;
use crate::text::Utterance;
use crate::time::{scan, scan_duration};
use regex::Regex;

/// How sure the network must be when the open question takes any words, a title for one: "Was schenke ich Ben" may be one.
const SURE: f32 = 0.90;
/// "Kaffee?", "Was?" and "Wie lange?" ask for nothing new.
const QUESTION_WORDS: usize = 3;

/// What a sentence looks like next to the question for a time, without a "No," or "Okay," in front.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Looks {
    /// It begins with a time or a word that leads to one ("am besten morgen", "wie immer um 7"), or a time is all it says
    /// ("Trag morgen um 9 ein").
    Answer,
    /// It begins with a question word: "Wie wird …", "Um wie viel Uhr …".
    Question,
    Other,
}

impl Engine {
    /// Whether a sentence that asks for the same as the request behind `open` is about something else: "Erinnere mich um 5 an den
    /// Müll", but not "Erinnere mich um 5 daran, wenn es geht". A title may sound like a request and name a time ("Erinnere mich
    /// an den Termin morgen"), so there the time has to come first.
    pub(super) fn starts_over(open: &Pending, utt: &Utterance, lang: &LangPack) -> bool {
        let title = open.intent.ends_with(".title");
        if !title && !open.intent.ends_with(".time") {
            return false;
        }
        let (all, repeat) = (utt.norms(), &lang.time.repeat);
        let time = timed(&all, lang);
        let is_time = |i: usize| time[i] || lang.number(all[i]).is_some();
        let Some(about) = (0..all.len()).find(|&i| !time[i] && repeat.about.iter().chain(&repeat.clause).any(|w| w == all[i])) else { return false };
        let named = |i: usize| !lang.dialog.not_about.iter().any(|w| w == all[i]);
        (!title || time[..about].contains(&true)) && beside_time(&all, about + 1, is_time, lang).is_some_and(|i| named(about + 1) && named(i))
    }

    /// Whether `utt` is no answer to `open` but a request of its own, which then ends the question. The network is asked
    /// without the open question: with it, it takes every sentence for the answer.
    pub(super) fn is_new_request(&self, open: &Pending, utt: &Utterance, lang: &LangPack) -> bool {
        let base = open.intent.split('.').next().unwrap_or_default();
        let own = |label: &str| self.skills[open.skill].manifest.intents.iter().any(|i| i.id == base && i.acts.iter().any(|a| a == label));
        let hears = |sure: f32| {
            let found = self.classifier.classify(&utt.raw, &lang.code).into_iter().next().filter(|p| p.p >= sure)?;
            // "none" and what is only said in passing ("Danke") ask for nothing
            let asks = labels::module(&found.label).is_some_and(|m| m != "dialog") && !found.label.starts_with("smalltalk");
            (asks && !own(&found.label)).then_some(found.label)
        };
        let length = open.intent.ends_with(".duration");
        if length || open.intent.ends_with(".time") {
            return match looks(utt, lang, length) {
                Looks::Answer => false,
                Looks::Question => true,
                // "mach mal acht Uhr" sounds like an alarm and is the time for the reminder
                Looks::Other => hears(self.cutoff).is_some_and(|label| labels::group(&label) != Some("clock")),
            };
        }
        // a note may say anything
        if open.intent.ends_with(".text") || utt.len() < QUESTION_WORDS {
            return false;
        }
        (question(lang).is_match(&utt.norm) || utt.raw.trim_end().ends_with('?')) && hears(SURE).is_some()
    }
}

fn question(lang: &LangPack) -> Regex {
    Regex::new(&format!(r"^(?:{})\b", lang.nlu.question.join("|"))).expect("the question words are checked with the language")
}

/// Which words are a time, a day (also one that is not understood) or a length.
fn timed(all: &[&str], lang: &LangPack) -> Vec<bool> {
    let seen = scan(all, lang);
    let lengths = scan_duration(all, lang).map(|(_, used)| used);
    (0..all.len()).map(|i| seen.used[i] || seen.unknown.contains(&i) || lengths.as_ref().is_some_and(|l| l[i])).collect()
}

/// The first word from `from` on that is no time and adds something to one.
fn beside_time(all: &[&str], from: usize, is_time: impl Fn(usize) -> bool, lang: &LangPack) -> Option<usize> {
    let mut i = from;
    while i < all.len() {
        i += match LangPack::phrase_at(all, i, &lang.dialog.time_words) {
            _ if is_time(i) => 1,
            Some(n) => n,
            None => return Some(i),
        };
    }
    None
}

fn looks(utt: &Utterance, lang: &LangPack, length: bool) -> Looks {
    let words = &lang.dialog;
    let all = utt.norms();
    let from = all.iter().position(|w| !words.soft.iter().any(|s| s == w)).unwrap_or(all.len());
    let (all, time) = (&all[from..], &timed(&all, lang)[from..]);
    let Some(first) = all.first() else { return Looks::Answer };
    // "Wie wäre 9": a number alone may be the time
    let is_time = |i: usize| time.get(i) == Some(&true) || all.get(i).is_some_and(|w| lang.number(w).is_some());
    // the words of "Wie wäre es mit" at `n`
    let offer = |n: usize| words.time_offer.0.find(&all[n..].join(" ")).map_or(0, |m| m.as_str().split(' ').count());
    let answers = |n: usize| words.time_answer.0.is_match(&all[n..].join(" ")) || (offer(n) > 0 && is_time(n + offer(n)));

    let says_only_time = (0..all.len()).any(is_time) && beside_time(all, offer(0), is_time, lang).is_none();
    // "Telefonat 20 Minuten", but not "Regnet es in 20 Minuten"
    let names_length = || {
        let end = time.iter().rposition(|t| !t).map_or(0, |i| i + 1);
        let led = |i: usize| [&lang.time.in_words, &lang.time.unknown.purpose].iter().any(|w| w.iter().any(|w| w == all[i]));
        end < all.len() && end > 0 && !led(end - 1) && !utt.raw.trim_end().ends_with('?')
    };
    let asks = |n: usize| all.len() >= n + QUESTION_WORDS && question(lang).is_match(&all[n..].join(" ")) && !answers(n);
    if says_only_time {
        Looks::Answer
    } else if asks(0) || (!time[0] && words.time_answer.0.is_match(first) && asks(1)) {
        Looks::Question
    } else if time[0] || answers(0) || (length && names_length()) {
        Looks::Answer
    } else {
        Looks::Other
    }
}
