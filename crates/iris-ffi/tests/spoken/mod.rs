//! What the tests of speaking into a turn share.

#![allow(dead_code)] // each test file uses its own part

use crate::common::*;
use iris_ffi::{Interjection, IrisCore};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

pub const TURN: &str = "t1";
pub const PATIENCE: Duration = Duration::from_secs(10);

/// One request that the app calls [`TURN`].
pub fn turn(core: &IrisCore, words: &str) -> Value {
    say_with(core, words, &[], json!({"turn": TURN}))
}

pub fn interject(core: &IrisCore, words: &str) -> bool {
    core.agent_interject(TURN.into(), words.into()) != Interjection::Refused
}

pub fn stop(core: &IrisCore) -> bool {
    core.agent_stop(TURN.into())
}

pub fn timer(seconds: u32) -> (&'static str, Value) {
    ("timer_set", json!({"seconds": seconds}))
}

pub fn torch() -> (&'static str, Value) {
    ("flashlight_set", json!({"on": true}))
}

pub fn homework() -> (&'static str, Value) {
    ("school_homework", json!({}))
}

pub fn ids(r: &Value) -> Vec<&str> {
    r["done"].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap()).collect()
}

pub fn requests(fake: &Fake) -> Vec<Value> {
    fake.0.lock().unwrap().requests.clone()
}

pub fn timers(fake: &Fake) -> usize {
    fake.0.lock().unwrap().entries.iter().filter(|e| e["kind"] == "TIMER").count()
}

/// The last messages of a request as (role, content); the results of tools as they came.
pub fn end(request: &Value, count: usize) -> Vec<(String, String)> {
    let messages = request["messages"].as_array().unwrap();
    messages[messages.len() - count..].iter().map(|m| (m["role"].as_str().unwrap().into(), m["content"].as_str().unwrap_or_default().into())).collect()
}

pub fn user(words: &str) -> (String, String) {
    ("user".into(), words.into())
}

/// Every capability is there, the model gives `replies`, and the phone does `during` when it carries out an action.
pub fn world(replies: Vec<Value>, during: impl Fn(&IrisCore, &str) + Send + Sync + 'static) -> (Arc<IrisCore>, Fake) {
    let (core, fake) = setup_with(replies.into_iter().map(|r| (200, r)).collect(), true);
    let speaks = core.clone();
    fake.on_call(move |action, _| {
        during(&speaks, action);
        json!({"ok": true, "from": action})
    });
    (core, fake)
}
