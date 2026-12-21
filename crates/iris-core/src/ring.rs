//! Whether the user will notice a timer or a reminder. Every alert is planned through [`plan`], so no skill reports
//! one that nobody will hear.

use crate::entry::Entry;
use crate::host::{Capability, Host, HostError};
use serde_json::{json, Value};

/// The permission without which nothing rings, as a language model reads it: Iris may show her own notifications. Not
/// `notifications`, which is the access to those of other apps.
pub const PERMISSION: &str = "own_notifications";

/// What became of planning an entry's alert.
#[must_use = "an entry that will not ring must not be reported as if it did"]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ring {
    OnTime,
    /// Planned, but the phone may put it off: it allows Iris no exact alarms.
    MayBeLate,
    /// The user will not notice it. [`HostError::Denied`]: the permission is missing.
    Silent(HostError),
}

/// Plans the alert for `entry` with the host, in place of an earlier one.
pub fn plan(host: &dyn Host, entry: &Entry) -> Ring {
    match host.schedule(entry) {
        Err(error) => Ring::Silent(error),
        // a paused timer has no alarm that could be late; it gets one when it goes on
        Ok(()) if entry.remaining_ms == 0 && !host.has(Capability::RingExact) => Ring::MayBeLate,
        Ok(()) => Ring::OnTime,
    }
}

impl Ring {
    /// What a language model learns about an entry that is kept: nothing when it rings on time.
    pub fn facts(&self) -> Value {
        match self {
            Ring::OnTime => json!({}),
            Ring::MayBeLate => json!({"may_ring_late": true}),
            Ring::Silent(HostError::Denied) => json!({"will_ring": false, "permission": PERMISSION}),
            Ring::Silent(_) => json!({"will_ring": false}),
        }
    }

    /// The message that tells the user, by its key in a skill's or the core's own texts. `None`: there is nothing to tell.
    pub fn message_key(&self) -> Option<&'static str> {
        match self {
            Ring::OnTime => None,
            Ring::MayBeLate => Some("ring_late"),
            Ring::Silent(HostError::Denied) => Some("ring_denied"),
            Ring::Silent(_) => Some("ring_failed"),
        }
    }

    /// `said`, followed by the sentence `message` has for this outcome.
    pub fn told(&self, said: String, message: impl Fn(&str) -> String) -> String {
        match self.message_key() {
            Some(key) => format!("{said} {}", message(key)),
            None => said,
        }
    }
}
