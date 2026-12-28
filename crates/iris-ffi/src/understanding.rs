//! What the network makes of a sentence, as the JSON the app reads.

use iris_brain::{Scored, Understanding};
use iris_nlu::slots;
use std::collections::BTreeMap;

#[derive(serde::Serialize)]
struct ScoredJson<'a> {
    label: &'a str,
    p: f32,
}

#[derive(serde::Serialize)]
struct UnderstandingJson<'a> {
    acts: Vec<ScoredJson<'a>>,
    heads: BTreeMap<&'a str, ScoredJson<'a>>,
    rules_out: bool,
}

/// `{"acts": [{"label","p"}], "heads": {"name": {"label","p"}}, "rules_out"}`
pub fn json(mut u: Understanding, text: &str, rules_out: bool) -> Option<String> {
    correct_battery(&mut u, text);
    if let Some(top) = u.acts.first_mut() {
        top.label = corrected(std::mem::take(&mut top.label), text);
    }
    let json = UnderstandingJson {
        acts: u.acts.iter().map(|s| ScoredJson { label: &s.label, p: s.p }).collect(),
        heads: u.heads.iter().map(|(n, s)| (n.as_str(), ScoredJson { label: &s.label, p: s.p })).collect(),
        rules_out,
    };
    serde_json::to_string(&json).ok()
}

/// The network takes some names for titles: "Ruf Aurelia Beispiel an" for music, which the phone would then play. A sentence
/// that asks for a call in so many words is one. To be removed once the network is trained on such names.
pub fn corrected(label: String, text: &str) -> String {
    let title = label.starts_with("music_") || label.starts_with("anime_") || ["song_recognize", "calculator", "none"].contains(&label.as_str());
    if title && slots::asks_to_call(text) { "call".to_string() } else { label }
}

/// The network answers every battery question with `attr` = `length`, also "Akkustand", so the sentence decides instead.
/// To be removed once a network trained on both kinds of question tells them apart.
fn correct_battery(u: &mut Understanding, text: &str) {
    if u.acts.first().is_none_or(|a| a.label != "battery") {
        return;
    }
    let label = if slots::battery_time(text) { "length" } else { "none" };
    for (_, attr) in u.heads.iter_mut().filter(|(name, _)| name == "attr") {
        *attr = Scored { label: label.to_string(), p: 1.0 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iris_brain::{Brain, Context};
    use std::path::Path;

    fn attr(u: Understanding, text: &str) -> String {
        let json: serde_json::Value = serde_json::from_str(&json(u, text, false).unwrap()).unwrap();
        json["heads"]["attr"]["label"].as_str().unwrap().to_string()
    }

    fn seen(act: &str, attr: &str) -> Understanding {
        let scored = |label: &str| Scored { label: label.to_string(), p: 0.9 };
        Understanding { acts: vec![scored(act)], heads: vec![("attr".to_string(), scored(attr))] }
    }

    #[test]
    fn only_a_battery_question_is_corrected() {
        assert_eq!(attr(seen("battery", "length"), "Akkustand"), "none");
        assert_eq!(attr(seen("battery", "none"), "Wie lange hält der Akku noch?"), "length");
        assert_eq!(attr(seen("list_ask", "length"), "Und die Dauer?"), "length");
        assert_eq!(attr(seen("list_ask", "room"), "Wie lange noch und wo?"), "room");
    }

    /// The whole way with the real network.
    #[test]
    fn the_battery_level_and_its_time_are_told_apart() {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/brain"));
        if !dir.join("brain.onnx").exists() {
            eprintln!("no network in {}: skipped", dir.display());
            return;
        }
        let brain = Brain::load(dir).unwrap();
        for (text, want) in [
            ("Akkustand", "none"),
            ("Wie voll ist der Akku?", "none"),
            ("What is my battery level?", "none"),
            ("Wie lange hält der Akku noch?", "length"),
            ("How long will the battery last?", "length"),
        ] {
            let u = brain.understand(&Context::default(), text).unwrap();
            assert_eq!(u.acts[0].label, "battery", "{text}");
            assert_eq!(attr(u, text), want, "{text}");
        }
    }
}
