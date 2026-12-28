//! What the app hears of a turn while it runs (`Phone::agent_event`). The sentences are invented examples.

mod common;

use common::*;
use iris_ffi::IrisCore;
use serde_json::{json, Value};
use std::sync::{Arc, Barrier};

/// One request the app calls `name`.
fn named(core: &IrisCore, name: &str, words: &str) -> Value {
    let request = json!({
        "turn": name, "text": words, "lang": "de", "online": true,
        "settings": {"mode": "only_ai", "model": {"provider": {"kind": "open_router"}, "model": "m"}, "thinking": "off"},
    });
    serde_json::from_str(&core.agent_turn(request.to_string())).unwrap()
}

/// A reply that says `words` beside its calls.
fn beside(words: &str, made: &[(&str, Value)]) -> Value {
    let mut reply = calls(made);
    reply["choices"][0]["message"]["content"] = json!(words);
    reply
}

fn events(fake: &Fake) -> Vec<Value> {
    fake.0.lock().unwrap().events.clone()
}

/// Every event belongs to `turn`, and none is missing or out of order.
fn in_order(events: &[Value], turn: &str) {
    for (i, e) in events.iter().enumerate() {
        assert_eq!((&e["turn"], &e["seq"]), (&json!(turn), &json!(i + 1)), "{events:?}");
    }
}

#[test]
fn a_turn_reports_its_sentence_its_step_and_its_answer() {
    let (core, fake) = setup(vec![(200, beside("Ich sehe nach.", &[("school_homework", json!({"subject": "Mathe"}))])), (200, text("Arbeitsheft, Seite 12. Soll ich dich erinnern?"))]);
    let r = named(&core, "a7", "Was ist in Mathe auf?");
    assert_eq!((&r["text"], &r["expects_reply"]), (&json!("Arbeitsheft, Seite 12. Soll ich dich erinnern?"), &json!(true)));
    let events = events(&fake);
    in_order(&events, "a7");
    assert_eq!(events[1], json!({"turn": "a7", "seq": 2, "kind": "say", "id": 1, "text": "Ich sehe nach.", "state": "interim"}));
    // neither what was asked for nor what came of it
    assert_eq!(events[2], json!({"turn": "a7", "seq": 3, "kind": "step", "id": 2, "action": "school.homework", "word": "Hausaufgaben", "state": "started"}));
    assert_eq!(events[3], json!({"turn": "a7", "seq": 4, "kind": "step", "id": 2, "action": "school.homework", "word": "Hausaufgaben", "state": "finished", "ok": true}));
    assert_eq!(events.last().unwrap()["state"], "answer");
}

#[test]
fn four_lookups_at_the_same_time_report_one_after_the_other() {
    let names = ["school_timetable", "school_homework", "school_exams", "school_messages"];
    let (core, fake) = setup(vec![(200, calls(&names.map(|n| (n, json!({}))))), (200, text("Alles da."))]);
    // none ends before all four have begun
    let all = Arc::new(Barrier::new(4));
    fake.on_call(move |action, _| {
        all.wait();
        if action == "school.exams" { json!({"ok": false, "error": "unavailable"}) } else { json!({"ok": true}) }
    });
    assert_eq!(named(&core, "b", "Was ist in der Schule los?")["kind"], "answer");
    let events = events(&fake);
    in_order(&events, "b");
    let steps: Vec<&Value> = events.iter().filter(|e| e["kind"] == "step").collect();
    assert!(steps[..4].iter().all(|e| e["state"] == "started") && steps[4..].iter().all(|e| e["state"] == "finished"), "{steps:?}");
    for started in &steps[..4] {
        let ends: Vec<_> = steps[4..].iter().filter(|e| e["id"] == started["id"] && e["action"] == started["action"]).collect();
        assert_eq!(ends.len(), 1, "{started}");
        let failed = started["action"] == "school.exams";
        assert_eq!((&ends[0]["ok"], ends[0].get("error")), (&json!(!failed), failed.then(|| json!("unavailable")).as_ref()));
    }
}

#[test]
fn an_exception_of_the_app_while_it_hears_an_event_ends_nothing() {
    let (core, fake) = setup(vec![(200, beside("Ich sehe nach.", &[("school_homework", json!({})), ("school_exams", json!({}))])), (200, text("Nichts auf."))]);
    fake.0.lock().unwrap().fails_at_events = true;
    let r = named(&core, "c", "Was ist auf?");
    assert_eq!((&r["kind"], &r["text"], &r["expects_reply"]), (&json!("answer"), &json!("Nichts auf."), &json!(false)));
    in_order(&events(&fake), "c");
}

#[test]
fn a_tick_goes_on_under_the_name_the_app_gives_it() {
    let (core, fake) = setup(vec![(200, calls(&[("notification_reply", json!({"from": "Alex", "message": "Bin gleich da."}))])), (200, text("Ist raus."))]);
    let asked = named(&core, "d", "Antworte Alex, dass ich gleich da bin");
    assert_eq!((&asked["kind"], asked.get("expects_reply")), (&json!("confirm"), None));
    assert!(events(&fake).is_empty(), "what waits for a yes is not being carried out");
    let r: Value = serde_json::from_str(&core.agent_confirm(asked["id"].as_str().unwrap().into(), true, "e".into())).unwrap();
    assert_eq!(r["kind"], "answer", "{r}");
    let events = events(&fake);
    in_order(&events, "e");
    assert_eq!((&events[0]["action"], &events[0]["word"]), (&json!("notification.reply"), &json!("Benachrichtigungen")));
    assert_eq!(fake.said("answer"), ["Ist raus."]);
}
