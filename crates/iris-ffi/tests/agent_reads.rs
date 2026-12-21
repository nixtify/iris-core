//! Lookups on the phone that the model asks for together: they overlap, their results keep the order of the calls,
//! and an exception of the app in one of them costs only that one. The sentences are invented examples.

mod common;

use common::*;
use iris_ffi::IrisCore;
use serde_json::{json, Value};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// How long a call waits for the others before the test fails; far more than a loaded machine needs.
const PATIENCE: Duration = Duration::from_secs(10);

fn turn(core: &IrisCore) -> Value {
    let request = json!({
        "text": "Was steht morgen in der Schule an?",
        "lang": "de",
        "online": true,
        "settings": {"mode": "only_ai", "tier": "auto", "models": {"standard": {"provider": {"kind": "open_router"}, "model": "std", "private": false}}},
    });
    serde_json::from_str(&core.agent_turn(request.to_string())).unwrap()
}

/// The results of the lookups as the model got them with the second request, in order.
fn told(fake: &Fake) -> Vec<Value> {
    let w = fake.0.lock().unwrap();
    let messages = w.requests[1]["messages"].as_array().unwrap();
    messages.iter().filter(|m| m["role"] == "tool").map(|m| serde_json::from_str(m["content"].as_str().unwrap()).unwrap()).collect()
}

fn ids(r: &Value) -> Vec<&str> {
    r["done"].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap()).collect()
}

/// What the phone's calls tell each other: which began and which ended, in that order.
#[derive(Default)]
struct Log {
    began: Vec<String>,
    ended: Vec<String>,
}

#[derive(Default)]
struct Meeting(Mutex<Log>, Condvar);

impl Meeting {
    fn note(&self, change: impl FnOnce(&mut Log)) {
        change(&mut self.0.lock().unwrap());
        self.1.notify_all();
    }

    /// Waits until `reached`. False: it did not happen in time.
    fn wait(&self, reached: impl Fn(&Log) -> bool) -> bool {
        let (_log, timeout) = self.1.wait_timeout_while(self.0.lock().unwrap(), PATIENCE, |log| !reached(log)).unwrap();
        !timeout.timed_out()
    }
}

#[test]
fn two_lookups_overlap_and_the_one_that_ends_last_still_comes_first() {
    let (core, fake) = setup(vec![(200, calls(&[("school_timetable", json!({})), ("school_homework", json!({}))])), (200, text("Mathe, und das Arbeitsheft."))]);
    let meeting = Arc::new(Meeting::default());
    let m = meeting.clone();
    fake.on_call(move |action, _| {
        m.note(|log| log.began.push(action.to_string()));
        // neither goes on before the other has begun, and the first call ends only after the second
        let met = m.wait(|log| log.began.len() == 2) && (action == "school.homework" || m.wait(|log| log.ended.contains(&"school.homework".to_string())));
        m.note(|log| log.ended.push(action.to_string()));
        json!({"ok": met, "from": action})
    });
    let r = turn(&core);
    assert_eq!(r["kind"], "answer", "{r}");
    assert_eq!(meeting.0.lock().unwrap().ended, ["school.homework", "school.timetable"]);
    assert_eq!(told(&fake), [json!({"ok": true, "from": "school.timetable"}), json!({"ok": true, "from": "school.homework"})], "ok: false means the calls did not overlap");
    assert_eq!(ids(&r), ["school.timetable", "school.homework"]);
}

#[test]
fn at_most_four_lookups_run_at_the_same_time() {
    let lookup = |i: usize| ("school_timetable", json!({"days": i}));
    let made: Vec<(&str, Value)> = (1..=7).map(lookup).collect();
    let (core, fake) = setup(vec![(200, calls(&made)), (200, text("Fertig."))]);
    let meeting = Arc::new(Meeting::default());
    let m = meeting.clone();
    let most = Arc::new(Mutex::new(0));
    let peak = most.clone();
    fake.on_call(move |action, args| {
        m.note(|log| {
            log.began.push(action.to_string());
            let running = log.began.len() - log.ended.len();
            let mut peak = peak.lock().unwrap();
            *peak = running.max(*peak);
        });
        let met = m.wait(|log| log.began.len() >= 4);
        m.note(|log| log.ended.push(action.to_string()));
        json!({"ok": met, "days": args["days"]})
    });
    let r = turn(&core);
    assert_eq!(r["kind"], "answer", "{r}");
    assert_eq!(*most.lock().unwrap(), 4);
    assert_eq!(told(&fake), (1..=7).map(|i| json!({"ok": true, "days": i})).collect::<Vec<_>>());
}

#[test]
fn an_exception_in_one_lookup_fails_only_that_one() {
    let made = [("school_timetable", json!({})), ("school_homework", json!({})), ("school_exams", json!({}))];
    let (core, fake) = setup(vec![(200, calls(&made)), (200, text("Die Hausaufgaben konnte ich nicht laden.")), (200, text("Gern."))]);
    fake.on_call(|action, _| {
        assert_ne!(action, "school.homework", "the app threw an exception");
        json!({"ok": true, "from": action})
    });
    let r = turn(&core);
    assert_eq!(r["kind"], "answer", "{r}");
    assert_eq!(told(&fake), [json!({"ok": true, "from": "school.timetable"}), json!({"ok": false, "error": "failed"}), json!({"ok": true, "from": "school.exams"})]);
    assert_eq!(ids(&r), ["school.timetable", "school.homework", "school.exams"]);
    // the core goes on working
    assert_eq!(turn(&core)["text"], "Gern.");
}
