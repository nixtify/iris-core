//! What Iris does when the network is not sure enough to run a function: it says why it cannot and what
//! would help. A near miss becomes a question ("Meinst du Wecker oder Timer?"), a knowledge question says it
//! needs the online AI, a fragment asks what it refers to, noise gets an example. Pure and deterministic.

use crate::re::{re, Find};
use crate::words::{self, code};
use iris_core::labels;

/// One scored guess of the network.
#[derive(Debug, Clone, PartialEq)]
pub struct Prediction {
    pub label: String,
    pub p: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    Run(String),
    Clarify(String, String),
    Suggest(Vec<String>),
    Knowledge,
    Fragment,
    Unknown,
}

pub const CUTOFF: f32 = 0.60;

pub fn is_question(text: &str) -> bool {
    let t = text.trim();
    t.ends_with('?') || words::question().contains(t)
}

/// Kotlin's `trim().split(Regex("\\s+")).count { it.isNotEmpty() }`.
pub fn word_count(text: &str) -> usize {
    re(r"\s+").split_all(text.trim()).into_iter().filter(|w| !w.is_empty()).count()
}

/// `last` is the function of the previous turn. When the network is unsure and its runner-up is the previous
/// function, the sentence most likely continues that conversation, so the two swap places (a context prior;
/// it never overrides a confident guess).
pub fn plan(top0: &[Prediction], text: &str, last: Option<&str>) -> Plan {
    let top: Vec<Prediction> = match last {
        Some(l) if top0.len() >= 2 && top0[0].p < CUTOFF && top0[1].label == l && top0[0].label != l && top0[1].p >= 0.15 => {
            let mut v = vec![top0[1].clone()];
            v.extend(top0.iter().enumerate().filter(|(i, _)| *i != 1).map(|(_, p)| p.clone()));
            v
        }
        _ => top0.to_vec(),
    };
    let Some(first) = top.first() else {
        return if word_count(text) <= 2 { Plan::Fragment } else { Plan::Unknown };
    };
    let second0 = top.get(1);
    let both_functional = second0.is_some_and(|s| s.label != "none" && !first.label.starts_with("smalltalk") && !s.label.starts_with("smalltalk"));
    // sure enough and clearly ahead of the runner-up; a narrow win between two functions is asked back instead of guessed
    if first.label != "none" && first.p >= CUTOFF && !(both_functional && second0.unwrap().p >= 0.20 && first.p - second0.unwrap().p < 0.25) {
        return Plan::Run(first.label.clone());
    }
    let functional: Vec<&Prediction> = top.iter().filter(|p| p.label != "none" && !p.label.starts_with("smalltalk") && p.p >= 0.12).collect();
    if let Some(second) = top.get(1) {
        if first.label != "none" && second.label != "none" && first.p >= 0.30 && second.p >= 0.20 && first.p - second.p < 0.25 {
            return Plan::Clarify(first.label.clone(), second.label.clone());
        }
    }
    if first.label == "none" || first.p < 0.20 {
        if is_question(text) && word_count(text) >= 3 {
            return Plan::Knowledge;
        }
        if word_count(text) <= 3 {
            return Plan::Fragment;
        }
    }
    if !functional.is_empty() {
        return Plan::Suggest(functional.iter().take(2).map(|p| p.label.clone()).collect());
    }
    if is_question(text) {
        Plan::Knowledge
    } else {
        Plan::Unknown
    }
}

/// Plain names of what a label does, for questions back to the user (`[labels]` in `modules/<id>/lang/<code>.toml`).
pub fn name(label: &str, de: bool) -> String {
    labels::name(label, code(de)).map(str::to_string).unwrap_or_else(|| label.replace('_', " "))
}

/// What Iris says for a plan; the sentences are the `nlu.*` messages of the language pack.
pub fn message(plan: &Plan, de: bool, online_configured: bool, last_topic: Option<&str>) -> String {
    let lang = code(de);
    let say = |key: &str, args: &[(&str, &str)]| words::text(lang, key, args);
    match plan {
        Plan::Clarify(a, b) => say("nlu.clarify", &[("a", &name(a, de)), ("b", &name(b, de))]),
        Plan::Suggest(labels) => {
            let names: Vec<String> = labels.iter().map(|l| name(l, de)).collect();
            let or = format!(" {} ", say("nlu.or", &[]));
            say("nlu.suggest", &[("names", &names.join(&or))])
        }
        Plan::Knowledge => say(if online_configured { "nlu.knowledge_online" } else { "nlu.knowledge_offline" }, &[]),
        Plan::Fragment => match last_topic {
            Some(t) => say("nlu.fragment_topic", &[("topic", &name(t, de))]),
            None => say("nlu.fragment", &[]),
        },
        Plan::Unknown => say("nlu.unknown", &[]),
        Plan::Run(_) => String::new(),
    }
}

/// Whether an unsure sentence is worth a paid request to the online AI. A knowledge question is; a
/// sentence the network could not place and that is no real question is not (most often the speech
/// recogniser heard noise or nonsense): Iris asks back locally instead, which costs nothing.
pub fn worth_cloud(plan: &Plan, text: &str) -> bool {
    match plan {
        Plan::Knowledge => true,
        Plan::Unknown | Plan::Suggest(_) => (is_question(text) || asks_to_explain(text)) && word_count(text) >= 3,
        Plan::Run(_) | Plan::Clarify(_, _) | Plan::Fragment => false,
    }
}

/// "Erzähl mir etwas über ...", "Nenn drei Flüsse", "Explain ...": a knowledge request without a question mark.
fn asks_to_explain(text: &str) -> bool {
    words::explain().contains(text.trim())
}

/// A real conversation ("ich fühle mich heute mies, weil ...") goes to the online AI; a set phrase
/// ("hi", "danke", "wie geht's") keeps Iris's own answer.
pub fn conversation(label: &str, text: &str) -> bool {
    matches!(label, "smalltalk" | "smalltalk_feeling_bad" | "smalltalk_feeling_good" | "smalltalk_love" | "smalltalk_insult") && word_count(text) >= 4
}

#[cfg(test)]
mod cost_tests {
    use super::*;

    #[test]
    fn noise_and_fragments_stay_local_questions_go_out() {
        assert!(worth_cloud(&Plan::Knowledge, "wer hat den Eiffelturm gebaut"));
        assert!(!worth_cloud(&Plan::Unknown, "blau Fenster laufen Nudel"));
        assert!(!worth_cloud(&Plan::Unknown, "ähm also"));
        assert!(worth_cloud(&Plan::Unknown, "warum ist der Himmel blau"));
        assert!(worth_cloud(&Plan::Unknown, "erzähl mir etwas über den Eiffelturm"));
        assert!(worth_cloud(&Plan::Unknown, "Nenn drei Flüsse in Europa"));
        assert!(!worth_cloud(&Plan::Suggest(vec!["timer_set".into()]), "Timer Nudel Wasser"));
        assert!(!worth_cloud(&Plan::Fragment, "und dann?"));
        assert!(!worth_cloud(&Plan::Clarify("a".into(), "b".into()), "was meinst du"));
    }

    #[test]
    fn set_phrases_stay_local_conversation_goes_out() {
        assert!(!conversation("smalltalk_greeting", "hi wie geht es dir heute"));
        assert!(!conversation("smalltalk_feeling_bad", "mir gehts mies"));
        assert!(conversation("smalltalk_feeling_bad", "ich fühle mich heute richtig mies"));
        assert!(conversation("smalltalk", "ich hab heute meine Prüfung bestanden"));
    }
}
