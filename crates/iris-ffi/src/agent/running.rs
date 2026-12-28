//! The turns that have begun, so that the user can speak into one or stop it. Nobody who asks here waits for a turn.

use iris_agent::{Inbox, Said};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// What `agent_interject` made of a sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Interjection {
    /// It belongs to the call. The model reads it before its next reply, actions it had asked for and that have not begun
    /// are not carried out any more (lookups are), and the result answers it too.
    Taken,
    /// It was nothing but a word that stops ("Stopp"), and the call stops as with `agent_stop`: the app does the same.
    Stops,
    /// The app sends it with `agent_turn` as a request of its own: the call has not begun, is over or was stopped, or five
    /// sentences wait already.
    Refused,
}

impl From<Said> for Interjection {
    fn from(said: Said) -> Self {
        match said {
            Said::Taken => Self::Taken,
            Said::Stops => Self::Stops,
            Said::Refused => Self::Refused,
        }
    }
}

#[derive(Default)]
pub(super) struct Running(Mutex<Vec<(String, Inbox)>>);

/// One of them, until it is dropped, also by a panic (the app threw an exception).
pub(super) struct Reachable<'a> {
    running: &'a Running,
    pub inbox: Inbox,
}

impl Running {
    fn turns(&self) -> MutexGuard<'_, Vec<(String, Inbox)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `name`: the app's name for the call; without one it cannot be reached.
    pub fn begin(&self, name: &str) -> Reachable<'_> {
        let inbox = Inbox::default();
        self.turns().push((name.to_string(), inbox.clone()));
        Reachable { running: self, inbox }
    }

    /// The newest turn of this name.
    pub fn find(&self, name: &str) -> Option<Inbox> {
        self.turns().iter().rev().find(|(n, _)| n == name && !name.is_empty()).map(|(_, inbox)| inbox.clone())
    }
}

impl Drop for Reachable<'_> {
    fn drop(&mut self) {
        self.running.turns().retain(|(_, inbox)| !inbox.is(&self.inbox));
    }
}
