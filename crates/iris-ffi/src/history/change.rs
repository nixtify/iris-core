//! What the app says to keep and to delete.

use super::told::receiver;
use iris_agent::Provider;
use super::History;
use iris_agent::conversation;
use iris_store::history::{Completion, Content, Error, NO_ACTION};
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
        #[serde(default)]
        into: Option<i64>,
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
        #[serde(default)]
        provider: Option<Provider>,
    },
    Interrupted {
        place: i64,
        heard: String,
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
    let store = &history.store;
    match change {
        Change::Asked { text, provider, hidden, into } => store.write(|w| {
            // in one change, or another window could begin a conversation in between
            let conversation = match into {
                // said into the work on a question: it is where that one is, however long ago
                Some(question) => w.at(question)?.conversation,
                None => w.go_on(provider.as_ref().map(receiver).as_deref())?.id,
            };
            let said = w.add(&conversation, &Content { shown: !hidden, answers: into, ..Content::person(text) })?;
            Ok(json!({"talk": conversation, "place": said.place}))
        }),
        Change::Answered { to, text, by, action, informed, local, marks, failed, provider } => {
            // whoever wrote the answer knows it; the one the conversation is held with must then never read it
            let foreign = match &provider {
                Some(provider) if !local => {
                    let conversation = store.read(|r| Ok(r.at(to)?.conversation))?;
                    match history.note(&conversation, provider) {
                        Ok(()) => false,
                        Err(Error::OtherReceiver(_) | Error::Invalid { .. }) => true,
                        Err(e) => return Err(e),
                    }
                }
                _ => false,
            };
            let local = local || foreign || history.withheld().contains(&to);
            store.write(|w| {
                let content = match by {
                    By::Model => Content { informed, action, ..Content::model(text, true) },
                    By::Phone => Content::phone(text, action.unwrap_or_else(|| NO_ACTION.into())),
                };
                let state = if failed { Completion::Failed } else { Completion::Complete };
                let content = Content { answers: Some(to), local, marks, state, ..content };
                let answer = w.add(&w.at(to)?.conversation, &content)?;
                Ok(json!({"place": answer.place}))
            })
        }
        Change::Interrupted { place, heard } => store.write(|w| w.heard(place, conversation::length(&heard))).map(|()| json!({})),
        Change::Delete { talk } => store.write(|w| w.forget_conversation(&talk)).map(|()| json!({})),
        Change::DeleteAll {} => store.write(|w| w.forget_everything()).map(|()| json!({})),
    }
}
