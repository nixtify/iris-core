//! What the user of a case says or does while Iris works: a sentence (`interject`) or a stop (`stop_after`), right after
//! the turn's n-th action.

use super::case::Turn;
use iris_ffi::{Interjection, IrisCore};
use serde_json::Value;
use std::sync::Weak;

/// One thing the user does during a turn.
#[derive(Clone, Debug, PartialEq)]
enum Does {
    Says(String),
    Stops,
}

/// What is still to come in the running turn.
#[derive(Default)]
pub struct Interruptions {
    core: Weak<IrisCore>,
    /// The name of the running call.
    turn: String,
    /// The actions that have ended in this turn.
    ended: usize,
    waiting: Vec<(usize, Does)>,
}

/// An interruption that is due now. [`Due::happens`] calls the core, so nothing may be locked then.
pub struct Due {
    core: Weak<IrisCore>,
    turn: String,
    does: Does,
}

impl Interruptions {
    pub fn new(core: Weak<IrisCore>, name: &str, turn: &Turn) -> Self {
        let says = turn.interject.iter().map(|i| (i.after, Does::Says(i.say.clone())));
        let waiting = says.chain(turn.stop_after.map(|after| (after, Does::Stops))).collect();
        Self { core, turn: name.into(), ended: 0, waiting }
    }

    /// Counts an event of the turn; what the user does right after it.
    pub fn after(&mut self, event: &Value) -> Vec<Due> {
        if event["kind"] != "step" || event["state"] != "finished" {
            return Vec::new();
        }
        self.ended += 1;
        let (due, waiting) = std::mem::take(&mut self.waiting).into_iter().partition(|(after, _)| *after == self.ended);
        self.waiting = waiting;
        due.into_iter().map(|(_, does)| Due { core: self.core.clone(), turn: self.turn.clone(), does }).collect()
    }

    /// Why an interruption of the case never came: the turn had fewer actions.
    pub fn left(&self) -> Option<String> {
        let (after, does) = self.waiting.first()?;
        Some(format!("{does:?} was to come after action {after}, and the turn had {}", self.ended))
    }
}

impl Due {
    /// The user speaks or stops. An error when the turn no longer takes it.
    pub fn happens(self) -> Result<(), String> {
        let Some(core) = self.core.upgrade() else { return Err("the core is gone".into()) };
        let taken = match &self.does {
            Does::Says(text) => core.agent_interject(self.turn, text.clone()) != Interjection::Refused,
            Does::Stops => core.agent_stop(self.turn),
        };
        if taken { Ok(()) } else { Err(format!("the turn did not take {:?}", self.does)) }
    }
}
