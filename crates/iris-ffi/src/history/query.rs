//! What the chat reads again: only what it showed.

use iris_store::history::{Error, History, Message, Reader, Role, Scope};
use serde::Deserialize;
use serde_json::{json, Value};

/// Most messages of one page.
const PAGE: usize = 200;

/// A request of [`super::History::query`].
#[derive(Deserialize)]
#[serde(tag = "get", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Query {
    TalkBefore {
        #[serde(default)]
        place: Option<i64>,
    },
    Talk {
        id: String,
    },
    Page {
        talk: String,
        #[serde(default)]
        before: Option<i64>,
        count: usize,
    },
}

pub(super) fn run(history: &History, query: Query) -> Result<Value, Error> {
    history.read(|r| match &query {
        Query::TalkBefore { place } => {
            let last = r.page(Scope::Everything, false, *place, 1)?.messages.pop();
            let talk = last.map(|message| talk(r, &message.conversation)).transpose()?;
            Ok(json!({ "talk": talk }))
        }
        Query::Talk { id } => match talk(r, id) {
            Ok(talk) => Ok(json!({ "talk": talk })),
            Err(Error::NotFound { .. }) => Ok(json!({"talk": null})),
            Err(e) => Err(e),
        },
        Query::Page { talk, before, count } => {
            let page = r.page(Scope::Conversation(talk), false, *before, (*count).min(PAGE))?;
            let messages: Vec<Value> = page.messages.iter().map(shown).collect();
            Ok(json!({"messages": messages, "earlier": page.earlier.is_some()}))
        }
    })
}

fn talk(r: &Reader, id: &str) -> Result<Value, Error> {
    let conversation = r.conversation(id)?;
    let mut talk = json!({"id": conversation.id, "started_at": conversation.started_at});
    if let Some(topic) = &conversation.topic {
        talk["topic"] = json!(topic);
        if let Some(title) = r.topic(topic)?.title {
            talk["title"] = json!(title);
        }
    }
    Ok(talk)
}

fn shown(message: &Message) -> Value {
    let mut shown = json!({"place": message.place, "by_user": message.content.role == Role::User, "text": message.content.text, "at": message.at});
    if let Some(omitted) = message.omitted {
        shown["omitted"] = json!(omitted.name());
    }
    shown
}
