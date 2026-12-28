//! Lookups on the phone at the same time: a timetable and a weather report both wait for the network, so the model's
//! calls that only read do not wait for each other.

use super::run::call;
use crate::Phone;
use iris_agent::Events;
use iris_core::actions::Checked;
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::thread;

/// Most lookups that run at the same time.
const MAX_TOGETHER: usize = 4;

/// Carries out `actions` on the phone, at most [`MAX_TOGETHER`] at a time, and returns their results in the order of
/// `actions`. A call that panics (the app threw an exception) is `failed`; the others go on.
pub(super) fn together(phone: &dyn Phone, actions: &[Checked], events: &Events) -> Vec<Value> {
    let results: Vec<OnceLock<Value>> = actions.iter().map(|_| OnceLock::new()).collect();
    let next = AtomicUsize::new(0);
    let work = || {
        while let Some((action, result)) = actions.iter().zip(&results).nth(next.fetch_add(1, Ordering::Relaxed)) {
            // unwind safe: all that is shared is the phone, which the app keeps consistent across threads itself
            let value = events.step(&action.id, || catch_unwind(AssertUnwindSafe(|| call(phone, action, None))).unwrap_or_else(|_| failed()));
            let _ = result.set(value);
        }
    };
    thread::scope(|scope| {
        for _ in 1..actions.len().min(MAX_TOGETHER) {
            // a phone that has no thread left loses only speed: this thread works through the calls as well
            let _ = thread::Builder::new().name("iris-read".into()).spawn_scoped(scope, work);
        }
        work();
    });
    results.into_iter().map(|r| r.into_inner().unwrap_or_else(failed)).collect()
}

fn failed() -> Value {
    json!({"ok": false, "error": "failed"})
}
