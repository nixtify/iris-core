//! `usage` in the results of `agent_turn` and `agent_confirm`, with a fake model that streams. Invented examples.

mod common;

use common::*;
use serde_json::{json, Value};

fn took(mut reply: Value, input: u64, output: u64) -> (u16, Value) {
    reply["usage"] = json!({"prompt_tokens": input, "completion_tokens": output});
    reply["cost"] = json!({"usd": 0.5, "diem": 0});
    (200, reply)
}

fn numbers(result: &Value) -> Value {
    let mut usage = result["usage"].clone();
    let parts = usage.as_object_mut().unwrap_or_else(|| panic!("{result}")).remove("parts").unwrap();
    assert_eq!(parts.as_object().unwrap().len(), 7, "{parts}");
    usage
}

#[test]
fn every_result_says_what_it_took() {
    let ask = calls(&[("notification_reply", json!({"message": "Bin gleich da.", "from": "Alex"}))]);
    for sse in [true, false] {
        let (core, fake) = setup(vec![took(ask.clone(), 1_000, 20), took(text("Gesendet."), 1_100, 5), (200, text("Hallo.")), (429, json!({}))]);
        fake.0.lock().unwrap().sse = sse;
        let q = say(&core, "Antworte Alex, dass ich gleich da bin", &[]);
        assert_eq!((&q["kind"], numbers(&q)), (&json!("confirm"), json!({"rounds": 1, "input": 1_000, "output": 20, "cost_usd": 0.5, "unknown_rounds": 0})));
        let r = decide(&core, q["id"].as_str().unwrap(), true);
        assert_eq!((&r["kind"], numbers(&r)), (&json!("answer"), json!({"rounds": 1, "input": 1_100, "output": 5, "cost_usd": 0.5, "unknown_rounds": 0})));

        let unnamed = json!({"rounds": 1, "unknown_rounds": 1});
        let r = say(&core, "Hallo", &[]);
        assert_eq!((&r["kind"], numbers(&r)), (&json!("answer"), unnamed.clone()));
        let r = say(&core, "Hallo", &[]);
        assert_eq!((&r["error"], numbers(&r)), (&json!("rate_limit"), unnamed));
        // nobody was asked
        let nothing = json!({"rounds": 0, "unknown_rounds": 0});
        assert_eq!(numbers(&decide(&core, "gone", true)), nothing);
        let broken: Value = serde_json::from_str(&core.agent_turn("{".into())).unwrap();
        assert_eq!((&broken["error"], numbers(&broken)), (&json!("protocol"), nothing.clone()));
        let local = say_with(&core, "Wie spät ist es?", &[], json!({"online": false}));
        assert_eq!((&local["kind"], numbers(&local)), (&json!("local"), nothing));
    }
}
