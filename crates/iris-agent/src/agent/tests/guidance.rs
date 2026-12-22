//! When the model gets a module's guidance ([`crate::guidance`]): with the module's tools, and once.

use super::*;
use crate::guidance::{Source, MAX_OFFERED_TOKENS};

const TIMER: &str = "Look at the running timers first.";
const WEATHER: &str = "Name the place.";

/// Invented guidance for two modules, whatever the real ones say.
fn invented(id: &str) -> Option<&'static str> {
    match id {
        "timer" => Some(TIMER),
        "weather" => Some(WEATHER),
        _ => None,
    }
}

/// Runs a turn with the actions of `modules`, the first likely ones of them given, and returns the requests sent.
fn sent(guidance: Source, modules: &[&str], likely: &[&str], replies: Vec<Value>) -> Vec<Value> {
    let script = Script::new(replies);
    let (m, phone) = (model(), Phone::default());
    let actions: Vec<&Action> = every().into_iter().filter(|a| modules.contains(&a.family())).collect();
    let likely: Vec<String> = likely.iter().map(|m| m.to_string()).collect();
    let mut agent = Agent { guidance, ..Agent::new(script.clone()) };
    let outcome = agent.start(Request { likely: &likely, memory: "Mag Tee.", ..request("Was steht an?", &m, &actions) }, &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }), "{outcome:?}");
    script.sent()
}

fn system(request: &Value) -> &str {
    request["messages"][0]["content"].as_str().unwrap()
}

fn last_result(request: &Value) -> Value {
    serde_json::from_str(request["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap()).unwrap()
}

/// How often `text` stands anywhere in a request.
fn times(request: &Value, text: &str) -> usize {
    request.to_string().matches(text).count()
}

#[test]
fn an_offered_module_brings_its_guidance_in_the_instruction() {
    let with = sent(invented, &["timer", "weather"], &["timer"], vec![text("Nichts.")]);
    let without = sent(|_| None, &["timer", "weather"], &["timer"], vec![text("Nichts.")]);
    assert_eq!(times(&with[0], TIMER), 1);
    // the weather is not on offer yet
    assert_eq!(times(&with[0], WEATHER), 0);
    // nothing else changes, and without guidance the instruction has no trace of it
    assert_eq!(system(&with[0]).replace(&format!("\n\ntimer: {TIMER}"), ""), system(&without[0]));
    assert_eq!(system(&without[0]), prompt::system("de", &prompt::clock(NOW, "Europe/Berlin").unwrap(), "", "Mag Tee."));
}

#[test]
fn a_loaded_module_brings_its_guidance_in_the_result() {
    let load = calls(&[("load_module", json!({"modules": ["weather"]}))]);
    let sent = sent(invented, &["timer", "weather"], &["timer"], vec![load, text("Nichts.")]);
    assert_eq!(last_result(&sent[1]), json!({"ok": true, "tools": ["weather_show", "weather_forecast", "weather_hourly"], "guidance": {"weather": WEATHER}}));
    // the instruction stays as it was in the running turn, and nothing is said twice
    assert_eq!(system(&sent[1]), system(&sent[0]));
    assert_eq!((times(&sent[1], TIMER), times(&sent[1], WEATHER)), (1, 1));
}

#[test]
fn guidance_comes_once_however_often_a_module_is_asked_for() {
    let twice = calls(&[("load_module", json!({"modules": ["weather", "weather"]})), ("load_module", json!({"modules": ["weather"]})), ("load_module", json!({"modules": ["timer"]}))]);
    let sent = sent(invented, &["timer", "weather"], &["timer"], vec![twice, text("Nichts.")]);
    assert_eq!((times(&sent[1], TIMER), times(&sent[1], WEATHER)), (1, 1));
    // a tool stands in the request once as well
    assert_eq!(names(&sent[1]).iter().filter(|n| *n == "weather_show").count(), 1);
}

#[test]
fn a_loaded_module_without_guidance_has_no_field_for_it() {
    let load = calls(&[("load_module", json!({"modules": ["list", "weather"]}))]);
    let both = sent(invented, &["list", "timer", "weather"], &["timer"], vec![load, text("Nichts.")]);
    assert_eq!(last_result(&both[1])["guidance"], json!({"weather": WEATHER}));
    let load = calls(&[("load_module", json!({"modules": ["list"]}))]);
    let none = sent(invented, &["list", "timer"], &["timer"], vec![load, text("Nichts.")]);
    assert!(last_result(&none[1]).get("guidance").is_none());
}

#[test]
fn a_module_the_phone_cannot_carry_out_brings_no_guidance() {
    // the network finds the weather likely, but none of its actions is available
    let load = calls(&[("load_module", json!({"modules": ["weather"]}))]);
    let sent = sent(invented, &["list", "timer"], &["weather", "timer"], vec![load, text("Nichts.")]);
    assert_eq!(last_result(&sent[1]), json!({"ok": false, "error": "not_found"}));
    assert_eq!((times(&sent[1], TIMER), times(&sent[1], WEATHER)), (1, 0));
}

#[test]
fn guidance_without_room_is_left_out_and_named() {
    let long: Source = |id| ["timer", "weather"].contains(&id).then(|| &*"a".repeat(MAX_OFFERED_TOKENS * 2).leak());
    let script = Script::new(vec![text("Nichts."), text("Nichts.")]);
    let (m, phone, actions) = (model(), Phone::default(), every());
    let mut agent = Agent { guidance: long, ..Agent::new(script.clone()) };
    let likely = ["weather".to_string(), "timer".to_string()];
    let _ = agent.start(Request { likely: &likely, ..request("Was steht an?", &m, &actions) }, &phone);
    assert_eq!(agent.guidance_left_out(), ["timer"]);
    assert!(system(&script.sent()[0]).contains("\n\nweather: aaa") && !system(&script.sent()[0]).contains("timer: "));
    // the next turn starts afresh, also one that fails before it asks the model
    let _ = agent.start(Request { zone: "Nowhere", ..request("Und jetzt?", &m, &actions) }, &phone);
    assert!(agent.guidance_left_out().is_empty());
    let _ = agent.start(Request { likely: &likely[1..], ..request("Und der Timer?", &m, &actions) }, &phone);
    assert!(agent.guidance_left_out().is_empty());
}
