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

/// How a sentence begins, without a "No," or "Okay," in front.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Begins {
    /// With a time, or a word that leads to one: "am besten morgen", "wie immer um 7".
    Answer,
    /// With a question word: "Wie wird …", "Um wie viel Uhr …".
    Question,
    Other,
}

impl Engine {
    /// Whether `utt` is no answer to `open` but a request of its own, which then ends the question. The network is asked
    /// without the open question: with it, it takes every sentence for the answer.
    pub(super) fn is_new_request(&self, open: &Pending, utt: &Utterance, lang: &LangPack) -> bool {
        let begins = begins(utt, lang);
        let base = open.intent.split('.').next().unwrap_or_default();
        let own = |label: &str| self.skills[open.skill].manifest.intents.iter().any(|i| i.id == base && i.acts.iter().any(|a| a == label));
        let hears = |sure: f32| {
            let found = self.classifier.classify(&utt.raw, &lang.code).into_iter().next().filter(|p| p.p >= sure)?;
            // "none" and what is only said in passing ("Danke") ask for nothing
            let asks = labels::module(&found.label).is_some_and(|m| m != "dialog") && !found.label.starts_with("smalltalk");
            (asks && !own(&found.label)).then_some(found.label)
        };
        if open.intent.ends_with(".time") || open.intent.ends_with(".duration") {
            return match begins {
                Begins::Answer => false,
                Begins::Question => true,
                // "mach mal acht Uhr" sounds like an alarm and is the time for the reminder
                Begins::Other => hears(self.cutoff).is_some_and(|label| labels::group(&label) != Some("clock")),
            };
        }
        (begins == Begins::Question || utt.raw.trim_end().ends_with('?')) && hears(SURE).is_some()
    }
}

fn begins(utt: &Utterance, lang: &LangPack) -> Begins {
    let all = utt.norms();
    let lengths = scan_duration(&all, lang).map(|(_, used)| used);
    let time: Vec<bool> = scan(&all, lang).used.iter().enumerate().map(|(i, used)| *used || lengths.as_ref().is_some_and(|l| l[i])).collect();
    let from = all.iter().position(|w| !lang.dialog.soft.iter().any(|s| s == w)).unwrap_or(all.len());
    let (words, time) = (&all[from..], &time[from..]);
    let Some(first) = words.first() else { return Begins::Answer };
    let question = Regex::new(&format!(r"^(?:{})\b", lang.nlu.question.join("|"))).expect("the question words are checked with the language");
    let answers = |n: usize| {
        let said = words[n..].join(" ");
        let offered = lang.dialog.time_offer.0.find(&said).map(|m| n + m.as_str().split(' ').count());
        lang.dialog.time_answer.0.is_match(&said) || offered.is_some_and(|next| time.get(next) == Some(&true) || words.get(next).is_some_and(|w| lang.number(w).is_some()))
    };
    // "Was?" or "Wie lange?" is about the open question
    let asks = |n: usize| words.len() >= n + 3 && question.is_match(&words[n..].join(" ")) && !answers(n);
    if asks(0) || (!time[0] && lang.dialog.time_answer.0.is_match(first) && asks(1)) {
        Begins::Question
    } else if time[0] || answers(0) {
        Begins::Answer
    } else {
        Begins::Other
    }
}
