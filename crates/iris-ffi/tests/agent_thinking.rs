//! How much the model thinks, across the boundary: the app says what the model can and what the user set, the core sends
//! the level and says which one it was (docs/adr/0008, decision 14). The sentences are invented examples.

mod common;

use common::*;
use serde_json::{json, Value};

/// Without the network every sentence is hard: nothing says that it is one plain request.
fn request(thinks: bool, levels: &[&str], thinking: &str) -> Value {
    json!({
        "text": "Was war gestern los?",
        "lang": "de",
        "online": true,
        "settings": {"mode": "only_ai", "model": {"provider": {"kind": "venice"}, "model": "some-model", "thinks": thinks, "levels": levels}, "thinking": thinking},
    })
}

/// The result, and what the request said about thinking.
fn turn(request: &Value) -> (Value, Option<Value>) {
    let (core, fake) = setup(vec![(200, text("Nichts Besonderes."))]);
    let result = serde_json::from_str(&core.agent_turn(request.to_string())).unwrap();
    let requests = &fake.0.lock().unwrap().requests;
    (result, requests.first().and_then(|r| r.get("reasoning").cloned()))
}

#[test]
fn the_result_says_the_level_that_was_sent() {
    let cases = [
        (request(true, &["high", "low"], "auto"), json!("low"), Some(json!({"effort": "low"}))),
        (request(true, &["high", "low"], "high"), json!("high"), Some(json!({"effort": "high"}))),
        (request(true, &["high", "low"], "off"), json!("off"), Some(json!({"enabled": false}))),
        (request(true, &[], "auto"), json!("on"), None),
        (request(false, &[], "auto"), Value::Null, None),
    ];
    for (request, level, sent) in cases {
        let (result, reasoning) = turn(&request);
        assert_eq!((&result["kind"], &result["difficulty"]), (&json!("answer"), &json!("hard")), "{result}");
        assert_eq!((&result["reasoning"], &reasoning), (&level, &sent), "{request}");
        assert_eq!(result["model"], "some-model");
        assert!(result.get("tier").is_none() && result.get("unknown_level").is_none(), "{result}");
    }
}

/// Thoughts count against the limit: without more room a model that thinks for long would never come to its answer.
#[test]
fn a_model_that_thinks_gets_room_for_it() {
    let room = |mut request: Value, set: Option<u32>| {
        if let Some(tokens) = set {
            request["options"] = json!({"max_tokens": tokens});
        }
        let (core, fake) = setup(vec![(200, text("Nichts Besonderes."))]);
        core.agent_turn(request.to_string());
        let sent = fake.0.lock().unwrap().requests[0]["max_completion_tokens"].clone();
        sent
    };
    for (levels, thinking) in [(&["low"][..], "auto"), (&["low"], "low"), (&["low"], "on"), (&[], "auto"), (&[], "on")] {
        assert_eq!(room(request(true, levels, thinking), None), 4096, "{thinking} of {levels:?}");
        assert_eq!(room(request(true, levels, thinking), Some(300)), 300, "what the app sets counts");
    }
    // switched off, a level it does not have (which is off), the level that means off, and a model that cannot think
    for request in [request(true, &["low"], "off"), request(true, &["low"], "high"), request(true, &["none"], "none"), request(false, &[], "on")] {
        assert_eq!(room(request.clone(), None), 2048, "{request}");
    }
}

#[test]
fn a_fixed_level_the_model_does_not_have_is_reported() {
    let (result, reasoning) = turn(&request(true, &["low"], "max"));
    assert_eq!((&result["reasoning"], &result["unknown_level"]), (&json!("off"), &json!("max")), "{result}");
    assert_eq!(reasoning, Some(json!({"enabled": false})));
}

#[test]
fn an_answer_after_a_yes_still_says_the_level() {
    let (core, _fake) = setup(vec![(200, calls(&[("notification_reply", json!({"message": "Bin gleich da", "from": "Alex"}))])), (200, text("Ist raus."))]);
    let question: Value = serde_json::from_str(&core.agent_turn(request(true, &["low"], "low").to_string())).unwrap();
    assert_eq!((&question["kind"], &question["reasoning"]), (&json!("confirm"), &json!("low")), "{question}");
    let answer: Value = serde_json::from_str(&core.agent_confirm(question["id"].as_str().unwrap().into(), true, String::new())).unwrap();
    assert_eq!((&answer["kind"], &answer["reasoning"]), (&json!("answer"), &json!("low")), "{answer}");
}

#[test]
fn fields_of_an_earlier_version_fail_the_request() {
    let old = |pointer: &str, field: &str, value: Value| {
        let mut r = request(true, &[], "off");
        r["options"] = json!({"deny_data_collection": true, "max_tokens": 0});
        r.pointer_mut(pointer).unwrap()[field] = value;
        r
    };
    for r in [
        old("/settings", "tier", json!("auto")),
        old("/settings", "private_only", json!(false)),
        old("/settings", "models", json!({})),
        old("/settings/model", "private", json!(true)),
        old("/options", "reasoning", json!("off")),
    ] {
        let (result, _) = turn(&r);
        assert_eq!((&result["kind"], &result["error"]), (&json!("failed"), &json!("protocol")), "{r}");
    }
    assert_eq!(turn(&old("/options", "max_tokens", json!(100))).0["kind"], "answer");
}

#[test]
fn on_automatic_a_yes_is_answered_without_thinking() {
    let mut yes = request(true, &["low"], "auto");
    yes["text"] = json!("Ja, mach das.");
    let (result, reasoning) = turn(&yes);
    assert_eq!((&result["difficulty"], &result["reasoning"]), (&json!("talk"), &json!("off")), "{result}");
    assert_eq!(reasoning, Some(json!({"enabled": false})));
}
