//! What the app gets for the answer to a question it asked itself, from the network in this repository.

mod common;

use common::setup;
use serde_json::{json, Value};

#[test]
fn an_answer_that_rules_something_out_is_marked() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/brain");
    let (core, _) = setup(Vec::new());
    core.set_brain(dir.into(), iris_brain::default_library().to_string_lossy().into_owned());
    let understood = |text: &str, context: Value| -> Value {
        let answer = core.understand(text.into(), context.to_string());
        serde_json::from_str(&answer.unwrap_or_else(|| panic!("{:?}", core.brain_error()))).unwrap()
    };
    let choice = json!({"last": "call", "expect": "choice", "lang": "de"});
    // the network hears the same answer in both, and is as sure of it
    for (said, rules_out) in [("die erste", false), ("nicht die erste", true)] {
        let answer = understood(said, choice.clone());
        assert_eq!(answer["acts"][0]["label"], "op_pick", "{said}: {answer}");
        assert_eq!(answer["rules_out"], rules_out, "{said}: {answer}");
    }
    // a request of its own is judged by what the network takes it for: a fact keeps its "not"
    for (said, act, rules_out) in [
        ("Navigiere mich nach Bonn", "navigation", false),
        ("Navigiere mich nicht nach Bonn", "navigation", true),
        ("Merk dir, Anna mag das nicht", "memory_remember", false),
    ] {
        let answer = understood(said, json!({"lang": "de"}));
        assert_eq!((&answer["acts"][0]["label"], &answer["rules_out"]), (&json!(act), &json!(rules_out)), "{said}: {answer}");
    }
    // an app that does not say the language yet gets what it got before
    assert_eq!(understood("nicht die erste", json!({"last": "call", "expect": "choice"}))["rules_out"], false);
}
