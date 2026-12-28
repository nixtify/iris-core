//! Lookups on the phone at the same time: a timetable and a weather report both wait for the network, so the model's
//! calls that only read do not wait for each other.

use super::run::call;
use crate::Phone;
use iris_agent::events::STOPPED;
use iris_agent::{Events, Inbox};
use iris_core::actions::Checked;
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;

/// Most lookups that run at the same time.
const MAX_TOGETHER: usize = 4;

/// Lookups that several threads work through. They hold it together, because the turn may be gone before the last ends.
struct Work {
    phone: Arc<dyn Phone>,
    actions: Vec<Checked>,
    results: Vec<OnceLock<Value>>,
    next: AtomicUsize,
    events: Events,
    inbox: Inbox,
}

impl Work {
    fn through(&self) {
        while !self.inbox.stopped() {
            let Some((action, result)) = self.actions.iter().zip(&self.results).nth(self.next.fetch_add(1, Ordering::Relaxed)) else { return };
            // unwind safe: all that is shared is the phone, which the app keeps consistent across threads itself
            let look_up = || catch_unwind(AssertUnwindSafe(|| call(self.phone.as_ref(), action, None))).unwrap_or_else(|_| failed("failed"));
            let _ = result.set(self.events.step(&action.id, look_up));
            self.inbox.nudge();
        }
    }

    fn is_done(&self) -> bool {
        self.results.iter().all(|result| result.get().is_some())
    }
}

/// Carries out `actions` on the phone, at most [`MAX_TOGETHER`] at a time, and returns their results in the order of
/// `actions`. A call that panics (the app threw an exception) is `failed`; the others go on. When the user stops the turn,
/// nobody waits for the calls that still run: they are `stopped`, and what they bring is dropped.
pub(super) fn together(phone: &Arc<dyn Phone>, actions: &[Checked], events: &Events, inbox: &Inbox) -> Vec<Value> {
    let results = actions.iter().map(|_| OnceLock::new()).collect();
    let work = Arc::new(Work { phone: phone.clone(), actions: actions.to_vec(), results, next: AtomicUsize::new(0), events: events.clone(), inbox: inbox.clone() });
    let threads = (0..actions.len().min(MAX_TOGETHER)).filter(|_| {
        let work = work.clone();
        thread::Builder::new().name("iris-read".into()).spawn(move || work.through()).is_ok()
    });
    if threads.count() == 0 {
        // a phone that has no thread left loses speed, and a stop then waits for the call that runs
        work.through();
    }
    inbox.wait_until(|| work.is_done());
    if inbox.stopped() {
        events.stop();
    }
    work.results.iter().map(|result| result.get().cloned().unwrap_or_else(|| failed(STOPPED))).collect()
}

fn failed(error: &str) -> Value {
    json!({"ok": false, "error": error})
}
