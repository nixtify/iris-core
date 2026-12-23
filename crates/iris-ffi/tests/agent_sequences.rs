//! Timer sequences across the boundary: only a phone that says it moves them on (`timer_sequence`) is offered them, and
//! the steps reach it in the JSON of the entry. The names are invented.

mod common;

use common::*;
use serde_json::{json, Value};

fn request() -> String {
    json!({
        "text": "Timer erst 10 Minuten Nudeln, dann 5 Minuten ziehen lassen", "lang": "de", "online": true,
        "settings": {"mode": "only_ai", "tier": "auto", "models": {"standard": {"provider": {"kind": "open_router"}, "model": "std", "private": false}}},
    })
    .to_string()
}

fn cooking() -> Value {
    json!({"label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600, "wait": true}, {"name": "ziehen lassen", "seconds": 300}]})
}

/// Loads the timers and calls `tool`. Returns the result of the call, the phone, and the tools the model had by then.
fn turn(tool: &str, args: Value, missing: &[&'static str], stored: Vec<Value>) -> (Value, Fake, Vec<String>) {
    let (core, fake) = setup_with(vec![(200, calls(&[("load_module", json!({"modules": ["timer"]}))])), (200, calls(&[(tool, args)])), (200, text("Gut."))], true);
    {
        let mut world = fake.0.lock().unwrap();
        (world.missing, world.entries) = (missing.to_vec(), stored);
    }
    let result: Value = serde_json::from_str(&core.agent_turn(request())).unwrap();
    assert_eq!(result["kind"], "answer", "{result}");
    let sent = fake.0.lock().unwrap().requests.clone();
    let tools = sent[1]["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap().to_string()).collect();
    let last = sent[2]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string();
    (serde_json::from_str(&last).unwrap(), fake, tools)
}

#[test]
fn the_phone_gets_the_steps_with_the_entry() {
    let (result, fake, tools) = turn("timer_sequence", cooking(), &[], Vec::new());
    assert!(tools.contains(&"timer_sequence".into()) && tools.contains(&"timer_skip".into()), "{tools:?}");
    assert_eq!(result["ok"], true, "{result}");
    let entries = fake.0.lock().unwrap().entries.clone();
    assert_eq!(entries.len(), 1);
    assert_eq!((&entries[0]["kind"], &entries[0]["title"], &entries[0]["due_at"], &entries[0]["duration_ms"]), (&json!("TIMER"), &json!("Kochen"), &json!(NOW + 600_000), &json!(600_000)));
    let steps = json!([{"name": "Nudeln", "duration_ms": 600_000, "wait": true}, {"name": "Ziehen lassen", "duration_ms": 300_000, "wait": false}]);
    assert_eq!(entries[0]["sequence"], json!({"steps": steps, "rounds": 1, "at": 0}));
}

#[test]
fn a_phone_that_cannot_move_them_on_is_offered_none() {
    for (tool, args) in [("timer_sequence", cooking()), ("timer_skip", json!({}))] {
        let (result, fake, tools) = turn(tool, args, &["timer_sequence"], Vec::new());
        assert!(tools.contains(&"timer_set".into()) && !tools.contains(&"timer_sequence".into()) && !tools.contains(&"timer_skip".into()), "{tools:?}");
        // a model that calls it anyway is refused, and no timer rings for the first step only
        assert_eq!(result["ok"], false, "{result}");
        assert!(fake.0.lock().unwrap().entries.is_empty());
    }
}

#[test]
fn steps_that_cannot_be_read_do_not_hide_the_other_timers() {
    let timer = |id: &str, title: &str, minutes: i64| json!({"id": id, "kind": "TIMER", "title": title, "due_at": NOW + minutes * 60_000, "duration_ms": minutes * 60_000});
    let mut broken = timer("a", "Kochen", 10);
    broken["sequence"] = json!({"steps": [], "rounds": 1, "at": 7});
    let (result, _, _) = turn("timer_show", json!({}), &[], vec![broken, timer("b", "Tee", 3)]);
    let shown: Vec<(&Value, &Value)> = result["timers"].as_array().unwrap().iter().map(|t| (&t["label"], &t["left_seconds"])).collect();
    assert_eq!(shown, [(&json!("Kochen"), &json!(600)), (&json!("Tee"), &json!(180))]);
}
