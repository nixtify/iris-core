//! `agent_turn` across the boundary, with a fake phone and a fake model: where a request goes in each mode, the core's
//! skills and the phone's own actions as tools, confirmation, and what the app is told after a failure. The sentences
//! are invented examples.

mod common;

use common::*;
use iris_ffi::IrisCore;
use serde_json::{json, Value};

fn request(mode: &str, online: bool, text: &str) -> String {
    let model = |m: &str| json!({"provider": {"kind": "open_router"}, "model": m, "private": false});
    json!({
        "text": text,
        "lang": "de",
        "online": online,
        "settings": {"mode": mode, "tier": "auto", "models": {"blitz": model("fast"), "standard": model("std"), "max": model("big")}},
        "options": {"deny_data_collection": true},
    })
    .to_string()
}

fn turn(core: &IrisCore, mode: &str, online: bool, text: &str) -> Value {
    serde_json::from_str(&core.agent_turn(request(mode, online, text))).unwrap()
}

#[test]
fn in_local_mode_nothing_goes_online() {
    let (core, fake) = setup(vec![]);
    let r = turn(&core, "local", true, "Setz Milch und Eier auf die Einkaufsliste");
    assert_eq!((r["kind"].as_str(), r["offline"].as_bool(), r["reason"].as_str()), (Some("local"), Some(false), Some("mode_local")));
    assert!(fake.0.lock().unwrap().requests.is_empty());
}

#[test]
fn a_shopping_sentence_becomes_list_entries_not_a_reminder() {
    let (core, fake) = setup(vec![
        (200, calls(&[("list_add", json!({"list": "Einkauf", "items": ["Milch", "Eier"]}))])),
        (200, text("Milch und Eier stehen auf der Einkaufsliste.")),
    ]);
    let r = turn(&core, "ai_first", true, "Setz Milch und Eier auf die Einkaufsliste");
    assert_eq!(r["kind"], "answer", "{r}");
    assert_eq!(r["done"][0]["id"], "list.add");
    assert_eq!(r["replies"].as_array().unwrap().len(), 1, "the skill's reply goes to the app, with its card");
    let w = fake.0.lock().unwrap();
    let items: Vec<&str> = w.entries.iter().filter(|e| e["kind"] == "LIST_ITEM").map(|e| e["title"].as_str().unwrap()).collect();
    assert_eq!(items, ["Milch", "Eier"]);
    assert!(w.entries.iter().all(|e| e["kind"] != "REMINDER"));
    // the model was offered the tools and told what came of the call
    assert_eq!(w.requests[0]["tool_choice"], "auto");
    assert!(w.requests[1]["messages"].as_array().unwrap().iter().any(|m| m["role"] == "tool"));
}

/// "Es läuft kein Timer." is no reply to something that was done: the app would show it as the one of the list.
#[test]
fn only_what_worked_has_a_reply() {
    let (core, _fake) = setup(vec![
        (200, calls(&[("list_add", json!({"list": "Einkauf", "items": ["Milch"]})), ("timer_cancel", json!({}))])),
        (200, text("Milch steht drauf, ein Timer läuft nicht.")),
    ]);
    let r = turn(&core, "ai_first", true, "Setz Milch auf die Einkaufsliste und stopp den Timer");
    let done: Vec<_> = r["done"].as_array().unwrap().iter().map(|a| (a["id"].as_str().unwrap(), a["result"]["ok"].as_bool().unwrap())).collect();
    assert_eq!(done, [("list.add", true), ("timer.cancel", false)], "{r}");
    let replies = r["replies"].as_array().unwrap();
    assert_eq!(replies.len(), 1, "{r}");
    assert!(replies[0]["text"].as_str().unwrap().contains("Milch"), "{r}");
}

#[test]
fn an_action_of_the_phone_is_handed_to_it_with_checked_arguments() {
    let (core, fake) = setup(vec![
        (200, calls(&[("school_timetable", json!({"date": "2026-11-19", "days": 5}))])),
        (200, text("Morgen hast du um acht Mathe.")),
    ]);
    let r = turn(&core, "only_ai", true, "Zeig mir meinen Stundenplan für die Woche und ob ich Hausaufgaben habe");
    assert_eq!(r["kind"], "answer", "{r}");
    let w = fake.0.lock().unwrap();
    assert_eq!(w.calls, vec![("school.timetable".to_string(), json!({"date": "2026-11-19", "days": 5}))]);
}

#[test]
fn sending_waits_for_the_user_and_a_no_sends_nothing() {
    let reply = calls(&[("notification_reply", json!({"message": "Bin in zehn Minuten da", "from": "Alex"}))]);
    let (core, fake) = setup(vec![(200, reply.clone()), (200, text("Gut, ich schicke nichts."))]);
    let r = turn(&core, "only_ai", true, "Antworte Alex, dass ich in zehn Minuten da bin");
    assert_eq!((r["kind"].as_str(), r["action"].as_str(), r["risk"].as_str()), (Some("confirm"), Some("notification.reply"), Some("send")), "{r}");
    assert_eq!(json!(open(&core)), r["open"]);
    assert_eq!(r["open"][0]["id"], r["id"]);
    assert!(fake.0.lock().unwrap().replies.is_empty(), "nothing is sent before the answer");
    let r = answer(&core, false);
    assert_eq!(r["kind"], "answer", "{r}");
    assert!(fake.0.lock().unwrap().replies.is_empty());
    assert_eq!((open(&core).len(), &r["open"]), (0, &json!([])));
}

#[test]
fn a_yes_sends_once_without_a_second_question() {
    let reply = calls(&[("notification_reply", json!({"message": "Bin in zehn Minuten da", "from": "Alex"}))]);
    let (core, fake) = setup(vec![(200, reply), (200, text("Gesendet."))]);
    let id = turn(&core, "only_ai", true, "Antworte Alex, dass ich in zehn Minuten da bin")["id"].as_str().unwrap().to_string();
    let r = decide(&core, &id, true);
    assert_eq!(r["kind"], "answer", "{r}");
    assert_eq!(fake.0.lock().unwrap().replies, vec![("k1".to_string(), "Bin in zehn Minuten da".to_string())]);
    assert!(!core.awaits_answer(), "the skill did not ask again");
    // a second tick does nothing, and the app has nothing to answer itself
    assert_eq!(decide(&core, &id, true), json!({"kind": "failed", "error": "not_found", "open": []}));
    assert_eq!(fake.0.lock().unwrap().replies.len(), 1);
}

#[test]
fn a_new_request_leaves_the_question_open_and_carries_out_nothing() {
    let reply = calls(&[("notification_reply", json!({"message": "Ja", "from": "Alex"}))]);
    let (core, fake) = setup(vec![(200, reply), (200, text("Es ist 14 Uhr."))]);
    let id = turn(&core, "only_ai", true, "Antworte Alex mit Ja")["id"].clone();
    let r = turn(&core, "only_ai", true, "Wie spät ist es");
    assert_eq!((&r["kind"], &r["open"][0]["id"], &r["open"][0]["asked"]), (&json!("answer"), &id, &json!(false)), "{r}");
    assert!(fake.0.lock().unwrap().replies.is_empty());
}

#[test]
fn offline_the_ai_modes_answer_locally_and_say_so() {
    let (core, _) = setup(vec![]);
    for (mode, notice) in [("ai_first", false), ("mostly_ai", true), ("only_ai", true)] {
        let r = turn(&core, mode, false, "Zeig mir meinen Stundenplan für die Woche und ob ich Hausaufgaben habe");
        assert_eq!((r["kind"].as_str(), r["offline"].as_bool()), (Some("local"), Some(notice)), "{mode}: {r}");
    }
}

#[test]
fn after_a_failure_the_app_is_told_what_to_do() {
    // unreachable: AI first answers locally, only AI too but tells the user; a refused key is an error there
    for (mode, status, error, fallback) in [
        ("ai_first", 0, "network", "local"),
        ("only_ai", 0, "network", "local_with_notice"),
        ("only_ai", 401, "authentication", "error"),
        ("ai_first", 401, "authentication", "local"),
    ] {
        let (core, _) = setup(vec![(status, if status == 0 { Value::Null } else { json!({"error": {"message": "x"}}) })]);
        let r = turn(&core, mode, true, "Zeig mir meinen Stundenplan für die Woche und ob ich Hausaufgaben habe");
        assert_eq!((r["kind"].as_str(), r["error"].as_str(), r["fallback"].as_str()), (Some("failed"), Some(error), Some(fallback)), "{mode} {status}: {r}");
    }
}

#[test]
fn a_request_the_app_got_wrong_is_refused() {
    let (core, _) = setup(vec![]);
    let r: Value = serde_json::from_str(&core.agent_turn("{}".into())).unwrap();
    assert_eq!((r["kind"].as_str(), r["error"].as_str()), (Some("failed"), Some("protocol")));
}

#[test]
fn a_streamed_answer_is_shown_while_the_model_writes_it() {
    let (core, fake) = setup(vec![
        (200, calls(&[("list_add", json!({"list": "Einkauf", "items": ["Milch"]}))])),
        (200, text("Milch steht auf der Einkaufsliste.")),
    ]);
    fake.0.lock().unwrap().sse = true;
    let r = turn(&core, "ai_first", true, "Setz Milch auf die Einkaufsliste");
    assert_eq!(r["kind"], "answer", "{r}");
    assert_eq!(r["text"], "Milch steht auf der Einkaufsliste.");
    let w = fake.0.lock().unwrap();
    assert_eq!(w.shown, ["Milch", "Milch steht", "Milch steht auf", "Milch steht auf der", "Milch steht auf der Einkaufsliste."]);
    assert!(w.requests.iter().all(|r| r["stream"] == true));
}
