//! What the engine hands back: words to show, words to speak, something to draw, and the data a language model answers
//! from in place of the words.

use crate::entry::Entry;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyKind {
    /// A skill did what was asked.
    Done,
    /// A skill needs an answer; the microphone should open again.
    Question,
    /// A skill understood but could not do it.
    Failed,
    /// No skill claimed the utterance: the app may hand it to its language model.
    Unhandled,
}

/// Something the app draws next to the text. The engine says what, the app decides how.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Card {
    Entries { title: String, items: Vec<Entry> },
    Timer { entry: Entry },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub kind: ReplyKind,
    pub text: String,
    /// Spoken instead of `text` when the two differ.
    pub speech: Option<String>,
    pub card: Option<Card>,
    /// Which skill answered, for logs and tests.
    pub skill: String,
    pub intent: String,
    /// What a language model learns of this reply instead of `text`: an object of facts (a length, a time, a title),
    /// never a sentence. It stays in the core ([`Reply::tool_result`]); the app gets the text and the card.
    #[serde(skip)]
    pub data: Option<Value>,
    /// The stable code a language model gets when what it asked for did not happen, whatever the user is told.
    #[serde(skip)]
    pub error: Option<&'static str>,
    /// It was only done in a draft, so nothing of it counts before the user agrees. The text says it as if it were done.
    #[serde(skip)]
    pub preview: bool,
}

impl Reply {
    pub fn new(kind: ReplyKind, text: impl Into<String>) -> Self {
        Self { kind, text: text.into(), speech: None, card: None, skill: String::new(), intent: String::new(), data: None, error: None, preview: false }
    }
    pub fn done(text: impl Into<String>) -> Self {
        Self::new(ReplyKind::Done, text)
    }
    pub fn question(text: impl Into<String>) -> Self {
        Self::new(ReplyKind::Question, text)
    }
    pub fn failed(text: impl Into<String>) -> Self {
        Self::new(ReplyKind::Failed, text)
    }
    pub fn with_card(mut self, card: Card) -> Self {
        self.card = Some(card);
        self
    }
    /// The facts a language model answers from. `data` is an object.
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
    /// Why nothing happened, as a code, with what is needed to ask the user back (such as the entries that fit).
    pub fn with_error(mut self, code: &'static str, data: Value) -> Self {
        self.error = Some(code);
        self.with_data(data)
    }

    /// This reply as the result of a tool call: `{"ok": true, ...data}` or `{"ok": false, "error": "<code>", ...data}`.
    /// The model writes the answer, so it gets no sentence to repeat. A skill that gives no data yet (lists, until their
    /// new store: roadmap 2.4b) still hands over its text.
    pub fn tool_result(&self) -> Value {
        if self.kind == ReplyKind::Unhandled {
            return json!({"ok": false, "error": "unavailable"});
        }
        let error = self.error.or(match self.kind {
            ReplyKind::Question => Some("needs_answer"),
            ReplyKind::Failed => Some("failed"),
            _ => None,
        });
        let mut result = match error {
            Some(code) => json!({"ok": false, "error": code}),
            None => json!({"ok": true}),
        };
        match &self.data {
            Some(data) => {
                // a field of the data never says whether it worked
                for (key, value) in data.as_object().into_iter().flatten().filter(|(key, _)| !matches!(key.as_str(), "ok" | "error")) {
                    result[key] = value.clone();
                }
            }
            None if self.preview => {}
            None => result[if self.kind == ReplyKind::Question { "question" } else { "text" }] = json!(self.text),
        }
        if self.preview && error.is_none() {
            result["preview"] = json!(true);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_result_carries_the_data_and_not_the_sentence() {
        let done = Reply::done("Timer für 10 Minuten läuft.").with_data(json!({"seconds": 600}));
        assert_eq!(done.tool_result(), json!({"ok": true, "seconds": 600}));
        let several = Reply::failed("Welchen?").with_error("ambiguous", json!({"choices": ["a", "b"]}));
        assert_eq!(several.tool_result(), json!({"ok": false, "error": "ambiguous", "choices": ["a", "b"]}));
        // the user is told "nothing runs", which is no failure to them; the model asked for something that is not there
        let nothing = Reply::done("Es läuft kein Timer.").with_error("not_found", json!({"timers": []}));
        assert_eq!(nothing.tool_result(), json!({"ok": false, "error": "not_found", "timers": []}));
        let odd = json!({"ok": false, "error": "none", "seconds": 600});
        assert_eq!(Reply::done("Ja.").with_data(odd.clone()).tool_result(), json!({"ok": true, "seconds": 600}));
        assert_eq!(Reply::failed("Nein.").with_error("denied", odd).tool_result(), json!({"ok": false, "error": "denied", "seconds": 600}));
        assert_eq!(Reply::new(ReplyKind::Unhandled, "Das verstehe ich nicht.").tool_result(), json!({"ok": false, "error": "unavailable"}));
    }

    #[test]
    fn a_skill_without_data_still_hands_over_its_text() {
        assert_eq!(Reply::done("Notiert.").tool_result(), json!({"ok": true, "text": "Notiert."}));
        assert_eq!(Reply::failed("Nicht gefunden.").tool_result(), json!({"ok": false, "error": "failed", "text": "Nicht gefunden."}));
        assert_eq!(Reply::question("Welche?").tool_result(), json!({"ok": false, "error": "needs_answer", "question": "Welche?"}));
    }

    #[test]
    fn what_was_only_done_in_a_draft_says_so() {
        let mut moved = Reply::done("Verschoben.").with_data(json!({"title": "Radtour"}));
        moved.preview = true;
        assert_eq!(moved.tool_result(), json!({"ok": true, "title": "Radtour", "preview": true}));
        moved.error = Some("not_found");
        assert_eq!(moved.tool_result(), json!({"ok": false, "error": "not_found", "title": "Radtour"}));
    }

    #[test]
    fn the_app_gets_the_reply_as_before() {
        let reply = serde_json::to_value(Reply::done("Ja.").with_error("not_found", json!({"timers": []}))).unwrap();
        assert_eq!(reply, json!({"kind": "done", "text": "Ja.", "speech": null, "card": null, "skill": "", "intent": ""}));
    }
}
