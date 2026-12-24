//! The events of a turn on their way to the app ([`Phone::agent_event`]).

use crate::Phone;
use iris_agent::events::Event;
use iris_agent::Events;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

/// Reports to `phone` what happens in the call the app named `turn`. An exception of the app ends nothing: what it did
/// not show is in the result as well.
pub(super) fn to(phone: &Arc<dyn Phone>, turn: &str, lang: &str) -> Events {
    let phone = phone.clone();
    let send = move |event: &Event| {
        let Ok(event) = serde_json::to_string(event) else { return };
        // unwind safe: all that is shared is the phone, which the app keeps consistent across threads itself
        let _ = catch_unwind(AssertUnwindSafe(|| phone.agent_event(event)));
    };
    Events::new(turn, lang, Arc::new(send))
}

/// Whether `text` ends with a question. What may stand behind the mark (a quotation mark, an emoji) does not count.
pub(super) fn asks(text: &str) -> bool {
    text.trim_end_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '.' | '!' | '?' | '…' | '？' | '؟')).ends_with(['?', '？', '؟'])
}

#[cfg(test)]
mod tests {
    use super::asks;

    #[test]
    fn a_question_is_known_by_its_last_mark() {
        for text in ["Wann denn?", "Soll ich „Milch“ löschen, oder meinst du „Mehl“?", "Wirklich? 😊", "Er fragte: „Kommst du?“ "] {
            assert!(asks(text), "{text}");
        }
        for text in ["Morgen regnet es.", "Alles klar? Dann bis morgen!", "Hm? …", "Fertig 😊", ""] {
            assert!(!asks(text), "{text}");
        }
    }
}
