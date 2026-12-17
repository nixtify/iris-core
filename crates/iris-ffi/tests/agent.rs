//! `agent_turn` across the boundary, with a fake phone and a fake model: where a request goes in each mode, the core's
//! skills and the phone's own actions as tools, confirmation, and what the app is told after a failure. The sentences
//! are invented examples.

use iris_ffi::{Http, HttpRequest, HttpResponse, IrisCore, Phone};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// 2026-11-18 14:00 in Berlin.
const NOW: i64 = 1_795_006_800_000;

#[derive(Default)]
struct World {
    entries: Vec<Value>,
    calls: Vec<(String, Value)>,
    replies: Vec<(String, String)>,
    requests: Vec<Value>,
    answers: VecDeque<(u16, Value)>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<World>>);

impl Phone for Fake {
    fn now_ms(&self) -> i64 {
        NOW
    }
    fn zone(&self) -> String {
        "Europe/Berlin".into()
    }
    fn setting(&self, _key: String) -> Option<String> {
        None
    }
    fn schedule(&self, _entry: String) -> bool {
        true
    }
    fn unschedule(&self, _id: String) {}
    fn has_capability(&self, name: String) -> bool {
        matches!(name.as_str(), "schedule" | "notifications" | "school")
    }
    fn call(&self, action: String, args: String) -> String {
        self.0.lock().unwrap().calls.push((action, serde_json::from_str(&args).unwrap()));
        json!({"ok": true, "lessons": [{"time": "08:00", "subject": "Mathe"}]}).to_string()
    }
    fn task_lists(&self) -> Option<String> {
        None
    }
    fn create_task(&self, _task: String) -> Option<String> {
        None
    }
    fn create_event(&self, _event: String) -> Option<String> {
        None
    }
    fn set_alarm(&self, _alarm: String) -> Option<bool> {
        None
    }
    fn next_alarm(&self) -> Option<i64> {
        None
    }
    fn show_alarms(&self) -> bool {
        false
    }
    fn keep(&self, _key: String, _value: Option<String>) {}
    fn device(&self, _action: String) -> String {
        json!({"ok": false, "error": "missing"}).to_string()
    }
    fn restore(&self, _token: String) -> bool {
        false
    }
    fn now_playing(&self) -> Option<String> {
        None
    }
    fn notifications(&self, _from: String) -> Option<String> {
        Some(json!([{"key": "k1", "app": "Messenger", "title": "Alex", "text": "Wo bist du?", "can_reply": true}]).to_string())
    }
    fn reply_to(&self, key: String, message: String) -> bool {
        self.0.lock().unwrap().replies.push((key, message));
        true
    }
    fn entries(&self, kind: Option<String>) -> String {
        let w = self.0.lock().unwrap();
        let list: Vec<&Value> = w.entries.iter().filter(|e| kind.as_ref().is_none_or(|k| e["kind"] == json!(k))).collect();
        serde_json::to_string(&list).unwrap()
    }
    fn entry(&self, id: String) -> Option<String> {
        self.0.lock().unwrap().entries.iter().find(|e| e["id"] == json!(id)).map(Value::to_string)
    }
    fn put_entry(&self, entry: String) {
        let entry: Value = serde_json::from_str(&entry).unwrap();
        let mut w = self.0.lock().unwrap();
        w.entries.retain(|e| e["id"] != entry["id"]);
        w.entries.push(entry);
    }
    fn delete_entry(&self, id: String) -> bool {
        let mut w = self.0.lock().unwrap();
        let before = w.entries.len();
        w.entries.retain(|e| e["id"] != json!(id));
        w.entries.len() < before
    }
}

impl Http for Fake {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        let mut w = self.0.lock().unwrap();
        w.requests.push(serde_json::from_slice(&request.body).unwrap());
        let (status, body) = w.answers.pop_front().unwrap_or((0, Value::Null));
        HttpResponse { status, headers: Vec::new(), body: if body.is_null() { Vec::new() } else { body.to_string().into_bytes() } }
    }
}

fn calls(calls: &[(&str, Value)]) -> Value {
    let calls: Vec<Value> = calls
        .iter()
        .enumerate()
        .map(|(i, (name, args))| json!({"id": format!("c{i}"), "type": "function", "function": {"name": name, "arguments": args.to_string()}}))
        .collect();
    json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": calls}, "finish_reason": "tool_calls"}]})
}

fn text(t: &str) -> Value {
    json!({"choices": [{"message": {"role": "assistant", "content": t}, "finish_reason": "stop"}]})
}

fn setup(answers: Vec<(u16, Value)>) -> (Arc<IrisCore>, Fake) {
    let fake = Fake::default();
    fake.0.lock().unwrap().answers = answers.into();
    let core = IrisCore::new(Box::new(fake.clone()));
    core.set_http(Box::new(fake.clone()));
    (core, fake)
}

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
    assert_eq!((r["kind"].as_str(), r["id"].as_str(), r["risk"].as_str()), (Some("confirm"), Some("notification.reply"), Some("send")), "{r}");
    assert!(core.agent_waiting());
    assert!(fake.0.lock().unwrap().replies.is_empty(), "nothing is sent before the answer");
    let r: Value = serde_json::from_str(&core.agent_confirm(false)).unwrap();
    assert_eq!(r["kind"], "answer", "{r}");
    assert!(fake.0.lock().unwrap().replies.is_empty());
    assert!(!core.agent_waiting());
}

#[test]
fn a_yes_sends_once_without_a_second_question() {
    let reply = calls(&[("notification_reply", json!({"message": "Bin in zehn Minuten da", "from": "Alex"}))]);
    let (core, fake) = setup(vec![(200, reply), (200, text("Gesendet."))]);
    turn(&core, "only_ai", true, "Antworte Alex, dass ich in zehn Minuten da bin");
    let r: Value = serde_json::from_str(&core.agent_confirm(true)).unwrap();
    assert_eq!(r["kind"], "answer", "{r}");
    assert_eq!(fake.0.lock().unwrap().replies, vec![("k1".to_string(), "Bin in zehn Minuten da".to_string())]);
    assert!(!core.awaits_answer(), "the skill did not ask again");
    // a confirmation without a waiting turn does nothing
    let r: Value = serde_json::from_str(&core.agent_confirm(true)).unwrap();
    assert_eq!(r["error"], "protocol");
    assert_eq!(fake.0.lock().unwrap().replies.len(), 1);
}

#[test]
fn a_new_request_drops_the_waiting_action() {
    let reply = calls(&[("notification_reply", json!({"message": "Ja", "from": "Alex"}))]);
    let (core, fake) = setup(vec![(200, reply), (200, text("Es ist 14 Uhr."))]);
    turn(&core, "only_ai", true, "Antworte Alex mit Ja");
    turn(&core, "only_ai", true, "Wie spät ist es");
    assert!(!core.agent_waiting());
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
