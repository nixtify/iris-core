//! The fake phone and the fake model of the agent tests. The sentences are invented examples.
#![allow(dead_code)]

use iris_ffi::{Http, HttpRequest, HttpResponse, IrisCore, Phone};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// 2026-11-18 14:00 in Berlin.
pub const NOW: i64 = 1_795_006_800_000;

#[derive(Default)]
pub struct World {
    /// Every capability is there (the tool examples); otherwise only schedule, notifications and school.
    pub every_capability: bool,
    pub entries: Vec<Value>,
    pub calls: Vec<(String, Value)>,
    pub replies: Vec<(String, String)>,
    pub requests: Vec<Value>,
    pub answers: VecDeque<(u16, Value)>,
}

#[derive(Clone, Default)]
pub struct Fake(pub Arc<Mutex<World>>);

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
        self.0.lock().unwrap().every_capability || matches!(name.as_str(), "schedule" | "notifications" | "school")
    }
    fn asks_first(&self, action: String, _args: String) -> bool {
        action == "favorite.run"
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

pub fn calls(calls: &[(&str, Value)]) -> Value {
    let calls: Vec<Value> = calls
        .iter()
        .enumerate()
        .map(|(i, (name, args))| json!({"id": format!("c{i}"), "type": "function", "function": {"name": name, "arguments": args.to_string()}}))
        .collect();
    json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": calls}, "finish_reason": "tool_calls"}]})
}

pub fn text(t: &str) -> Value {
    json!({"choices": [{"message": {"role": "assistant", "content": t}, "finish_reason": "stop"}]})
}

pub fn setup(answers: Vec<(u16, Value)>) -> (Arc<IrisCore>, Fake) {
    setup_with(answers, false)
}

/// `every_capability`: the phone has everything a capability stands for, so every tool is on offer.
pub fn setup_with(answers: Vec<(u16, Value)>, every_capability: bool) -> (Arc<IrisCore>, Fake) {
    let fake = Fake::default();
    fake.0.lock().unwrap().answers = answers.into();
    fake.0.lock().unwrap().every_capability = every_capability;
    let core = IrisCore::new(Box::new(fake.clone()));
    core.set_http(Box::new(fake.clone()));
    (core, fake)
}

