//! What the app says to keep and to delete.

use super::told::receiver;
use iris_agent::Provider;
use iris_store::history::{Completion, Content, Error, History, NO_ACTION};
use serde::Deserialize;
use serde_json::{json, Value};

/// A request of [`super::History::apply`].
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Change {
    Asked {
        text: String,
        #[serde(default)]
        provider: Option<Provider>,
        #[serde(default)]
        hidden: bool,
    },
    Answered {
        to: i64,
        text: String,
        by: By,
        #[serde(default)]
        action: Option<String>,
        #[serde(default)]
        informed: Option<bool>,
        #[serde(default)]
        local: bool,
        #[serde(default)]
        marks: Vec<String>,
        #[serde(default)]
        failed: bool,
    },
    Delete {
        talk: String,
    },
    DeleteAll {},
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum By {
    Model,
    Phone,
}

pub(super) fn apply(history: &History, change: Change) -> Result<Value, Error> {
    match change {
        Change::Asked { text, provider, hidden } => history.write(|w| {
            // in one change, or another window could begin a conversation in between
            let conversation = w.go_on(provider.as_ref().map(receiver).as_deref())?;
            let said = w.add(&conversation.id, &Content { shown: !hidden, ..Content::person(text) })?;
            Ok(json!({"talk": conversation.id, "place": said.place}))
        }),
        Change::Answered { to, text, by, action, informed, local, marks, failed } => history.write(|w| {
            let content = match by {
                By::Model => Content { informed, action, ..Content::model(text, true) },
                By::Phone => Content::phone(text, action.unwrap_or_else(|| NO_ACTION.into())),
            };
            let state = if failed { Completion::Failed } else { Completion::Complete };
            let content = Content { answers: Some(to), local, marks, state, ..content };
            let answer = w.add(&w.at(to)?.conversation, &content)?;
            Ok(json!({"place": answer.place}))
        }),
        Change::Delete { talk } => history.write(|w| w.forget_conversation(&talk)).map(|()| json!({})),
        Change::DeleteAll {} => history.write(|w| w.forget_everything()).map(|()| json!({})),
    }
}
