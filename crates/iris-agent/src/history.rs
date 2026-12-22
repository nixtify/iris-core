//! The earlier texts of the conversation: which of them go along with a request, and whether one of them may repeat
//! what Iris looked up.

use crate::provider::Message;
use serde::Deserialize;

/// Most earlier messages of the conversation that are sent along.
pub const MAX_HISTORY: usize = 12;

/// One earlier message, as the host keeps it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Earlier {
    #[serde(flatten)]
    pub message: Message,
    /// For an answer: what [`crate::Agent::informed`] said about it. `None` counts as true: nobody knows what an answer
    /// of the phone, of another model or of an older app repeats.
    #[serde(default)]
    pub informed: Option<bool>,
}

impl Earlier {
    fn may_quote(&self) -> bool {
        matches!(self.message, Message::Assistant { .. }) && self.informed != Some(false)
    }
}

/// What goes to the model: the last [`MAX_HISTORY`] texts of the user and the assistant, oldest first, and whether one of
/// them may quote others. A message that is not sent does not count.
pub(crate) fn sent(history: &[Earlier]) -> (Vec<Message>, bool) {
    let texts = history.iter().filter(|e| match &e.message {
        Message::User { .. } => true,
        Message::Assistant { tool_calls, .. } => tool_calls.is_empty(),
        _ => false,
    });
    let texts: Vec<&Earlier> = texts.collect();
    let last = &texts[texts.len().saturating_sub(MAX_HISTORY)..];
    (last.iter().map(|e| e.message.clone()).collect(), last.iter().any(|e| e.may_quote()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn earlier(v: serde_json::Value) -> Earlier {
        serde_json::from_value(v).unwrap()
    }

    fn quotes(history: &[Earlier]) -> bool {
        sent(history).1
    }

    #[test]
    fn an_answer_may_quote_others_unless_it_says_otherwise() {
        let answer = |informed: serde_json::Value| earlier(json!({"role": "assistant", "content": "Ja.", "informed": informed}));
        assert!(quotes(&[earlier(json!({"role": "assistant", "content": "Ja."}))]), "a missing field counts as true");
        assert!(quotes(&[answer(json!(null))]) && quotes(&[answer(json!(true))]));
        assert!(!quotes(&[answer(json!(false))]));
        assert!(quotes(&[answer(json!(true)), answer(json!(false))]), "one is enough");
        // the user's own words are the user's
        assert!(!quotes(&[earlier(json!({"role": "user", "content": "Hallo"}))]) && !quotes(&[]));
    }

    #[test]
    fn only_what_is_sent_counts() {
        let user = earlier(json!({"role": "user", "content": "Hallo"}));
        let informed = earlier(json!({"role": "assistant", "content": "Alex schreibt: …", "informed": true}));
        let after = |n: usize| [vec![informed.clone()], vec![user.clone(); n]].concat();
        assert_eq!(sent(&after(MAX_HISTORY - 1)).0.len(), MAX_HISTORY);
        assert!(quotes(&after(MAX_HISTORY - 1)), "the oldest that is sent");
        assert!(!quotes(&after(MAX_HISTORY)), "one more and it is not sent any more");
    }
}
