//! The conversations across the boundary: the app says what was said, the core keeps it (`docs/adr/0009`, decision 8),
//! shows it again and tells the model of it. Requests and answers are JSON as documented on [`History`] and in
//! `docs/AI_INTEGRATION.md`.

mod change;
mod query;
mod told;

use iris_store::history::Error;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum HistoryError {
    /// `busy`: another connection kept the file for too long; trying again may work. `newer`: the file was written by a
    /// newer version of the app and stays untouched. `failed`: it cannot be opened.
    #[error("{code}")]
    Failed { code: String },
}

/// The conversations, in a file that only the core opens. Messages are kept as the person saw them, only on the device.
///
/// Every answer is a JSON object with `ok`. `{"ok": false, "error": "<code>"}` means that nothing was changed; the codes
/// are `protocol` (the request is not as documented), `not_found`, `invalid` (with `rule`), `busy` and `failed`.
/// Several can be open at once. Every call reads or writes the file: not for the main thread.
#[derive(uniffi::Object)]
pub struct History {
    store: iris_store::history::History,
    withheld: Mutex<HashSet<i64>>,
}

#[uniffi::export]
impl History {
    /// Opens the history in the directory `dir` and creates what is missing.
    #[uniffi::constructor]
    pub fn open(dir: String) -> Result<Arc<Self>, HistoryError> {
        let store = iris_store::history::History::open(Path::new(&dir)).map_err(|error| HistoryError::Failed { code: code(&error).into() })?;
        Ok(Self::over(store))
    }

    /// A history that leaves no file behind, for when the person does not want one kept: the conversation that goes on
    /// works as with a file, and is gone when the app stops.
    #[uniffi::constructor]
    pub fn in_memory() -> Result<Arc<Self>, HistoryError> {
        let store = iris_store::history::History::in_memory().map_err(|error| HistoryError::Failed { code: code(&error).into() })?;
        Ok(Self::over(store))
    }

    /// Keeps or deletes. `request` is one of:
    /// - `{"do":"asked","text":"...","provider":{"kind","base_url"}|null,"hidden":false,"into"?}`: what the person said, before
    ///   anything is done with it. `provider` is who it may be sent to (as in `settings.model` of `agent_turn`), null when
    ///   it stays on the device. It belongs to the conversation that goes on, or to a new one after 30 minutes without a
    ///   word or for another provider. `hidden`: the chat does not show it, such as what a tick stands for. Answers `talk`
    ///   (the conversation) and `place` (of this message: `agent_turn` takes it as `said`). `into`: the `place` of the
    ///   question into whose running turn this was said (`agent_interject`). It goes to that conversation, and a model
    ///   reads it with that question and its answer; it gets no answer of its own.
    /// - `{"do":"answered","to":<place>,"text":"...","by":"model"|"phone","action"?,"informed"?,"local"?,"marks"?,
    ///   "failed"?,"provider"?}`: what Iris answered to the message at `place`, as it was shown. Until this is said, no model reads
    ///   that message. `action` is the action an answer of the phone comes from, missing when it comes from none. Of such
    ///   an answer a model reads the action, never the text. `informed` is that of the result of `agent_turn`. `local`: the
    ///   line stays on the phone, no model reads the question or this answer. `marks`: the app's own names for what the
    ///   answer holds; `agent_turn` gives them back when it reads the answer for a request. `failed`: nothing came of it,
    ///   and no model reads the line. `provider`: the `provider` of the result the answer comes from. When the
    ///   conversation is held with another one, the answer is kept as `local`, and so is one to a message whose turn was
    ///   not allowed to tell of the conversation. Answers `place`.
    /// - `{"do":"interrupted","place":<place>,"heard":"..."}`: the person interrupted the answer at `place`; `heard` is
    ///   the start of it that was read aloud to them until then, "" for nothing; marks a voice leaves out do not count. A model that reads the conversation is
    ///   told that they heard no more. Said again, the last one counts.
    /// - `{"do":"delete","talk":"..."}`: deletes a conversation with everything made from it.
    /// - `{"do":"delete_all"}`: deletes everything.
    pub fn apply(&self, request: String) -> String {
        answered(parsed(&request).and_then(|change| change::apply(self, change).map_err(refused)))
    }

    /// Reads what the chat shows. `request` is one of:
    /// - `{"get":"talk_before","place":<place>|null}`: `talk`, the last conversation with a message before `place`, or the
    ///   last of all; null when there is none. A talk is `{"id","started_at","topic"?,"title"?}`.
    /// - `{"get":"talk","id":"..."}`: `talk` as it is now, null when it was deleted.
    /// - `{"get":"page","talk":"...","before":<place>|null,"count":<n>}`: `messages`, the last `count` of the talk before
    ///   that place, oldest first (`{"place","by_user","text","at","omitted"?}`; `omitted`: the text of this answer was
    ///   not kept), and `earlier`: whether there are more before them.
    pub fn query(&self, request: String) -> String {
        answered(parsed(&request).and_then(|query| query::run(&self.store, query).map_err(refused)))
    }
}

impl History {
    /// For callers in Rust and tests.
    pub fn over(store: iris_store::history::History) -> Arc<Self> {
        Arc::new(Self { store, withheld: Mutex::default() })
    }
}

fn parsed<T: DeserializeOwned>(request: &str) -> Result<T, Value> {
    serde_json::from_str(request).map_err(|_| json!({"error": "protocol"}))
}

fn answered(answer: Result<Value, Value>) -> String {
    let (mut object, ok) = match answer {
        Ok(result) => (result, true),
        Err(problem) => (problem, false),
    };
    object["ok"] = json!(ok);
    object.to_string()
}

fn refused(error: Error) -> Value {
    match &error {
        Error::Invalid { rule } => json!({"error": "invalid", "rule": rule}),
        _ => json!({"error": code(&error)}),
    }
}

fn code(error: &Error) -> &'static str {
    match error {
        Error::UnknownVersion { .. } => "newer",
        Error::NotFound { .. } => "not_found",
        error if error.busy() => "busy",
        _ => "failed",
    }
}
