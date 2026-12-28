//! What a turn of the agent reads of the conversation, and the note of who was told.

use super::History;
use iris_agent::conversation::cut_off;
use iris_agent::stored::{earlier, Said};
use iris_agent::{Earlier, Provider};
use iris_store::history::{Error, Message, Role, Source, NO_ACTION};
use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::{MutexGuard, PoisonError};

/// How many kept messages are looked at; the budget of the conversation takes the last of them.
const READ: usize = 48;

/// The conversation before a message, as the model may read it.
#[derive(Default)]
pub(crate) struct Told {
    pub history: Vec<Earlier>,
    /// What the app said the answers among them hold.
    pub marks: Vec<String>,
    conversation: Option<String>,
    /// The place of the message the turn is for.
    place: i64,
}

impl History {
    /// What was said before the message at `place`, in its conversation. A history that cannot be read, or a message
    /// that was deleted, gives nothing: the request goes on without it.
    pub(crate) fn told(&self, place: i64, lang: &str) -> Told {
        let read = self.store.read(|r| {
            let conversation = r.at(place)?.conversation;
            Ok((r.told(&conversation, place, READ)?, conversation))
        });
        let Ok((messages, conversation)) = read else { return Told { place, ..Told::default() } };
        let mut marks: Vec<String> = messages.iter().flat_map(|m| m.content.marks.iter().cloned()).collect();
        marks.sort();
        marks.dedup();
        let texts: Vec<Cow<str>> = messages.iter().map(|m| as_heard(m, lang)).collect();
        let history = earlier(messages.iter().zip(&texts).map(|(message, text)| said(message, text)), lang);
        Told { history, marks, conversation: Some(conversation), place }
    }

    /// Notes that `provider` is about to be told of the conversation and of the message the turn is for. False: it was
    /// held with another one, or nobody can note it. Then it is told nothing of what was said before, and the line of
    /// this message stays out of the conversation ([`History::withheld`]), so that the other one never reads it.
    pub(crate) fn sending(&self, told: &Told, provider: &Provider) -> bool {
        let noted = told.conversation.as_deref().is_some_and(|conversation| self.note(conversation, provider).is_ok());
        if !noted {
            self.withheld().insert(told.place);
        }
        noted
    }

    /// Notes the provider of a conversation. An address a turn would refuse is not written down: it may hold a key.
    pub(super) fn note(&self, conversation: &str, provider: &Provider) -> Result<(), Error> {
        if provider.endpoint().is_err() {
            return Err(Error::Invalid { rule: "conversation_receiver".into() });
        }
        let receiver = receiver(provider);
        self.store.write(|w| w.send_to(conversation, &receiver))
    }

    /// The places of messages that went to another provider than their conversation is held with. Only until the app
    /// stops: an answer to one of them comes while its turn is still there, and unanswered ones are read by nobody.
    pub(super) fn withheld(&self) -> MutexGuard<'_, HashSet<i64>> {
        self.withheld.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The text of `message`, an interrupted answer only as far as it was heard.
fn as_heard<'a>(message: &'a Message, lang: &str) -> Cow<'a, str> {
    match message.heard {
        Some(heard) => cut_off(&message.content.text, heard, lang),
        None => Cow::Borrowed(&message.content.text),
    }
}

fn said<'a>(message: &'a Message, text: &'a str) -> Said<'a> {
    let content = &message.content;
    match (content.role, content.source) {
        (Role::User, _) => Said::Person(text),
        (_, Source::Phone) => Said::Phone { action: content.action.as_deref().filter(|action| *action != NO_ACTION) },
        _ => Said::Model { text, informed: content.informed },
    }
}

/// The name under which a conversation notes who it was held with.
pub(super) fn receiver(provider: &Provider) -> String {
    match provider {
        Provider::OpenRouter => "open_router".into(),
        Provider::Venice => "venice".into(),
        Provider::Custom { base_url } => format!("custom:{base_url}"),
    }
}
