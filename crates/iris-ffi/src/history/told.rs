//! What a turn of the agent reads of the conversation, and the note of who was told.

use super::History;
use iris_agent::stored::{earlier, Said};
use iris_agent::{Earlier, Provider};
use iris_store::history::{Error, Message, Role, Source, NO_ACTION};

/// How many kept messages are looked at; the budget of the conversation takes the last of them.
const READ: usize = 48;

/// The conversation before a message, as the model may read it.
#[derive(Default)]
pub(crate) struct Told {
    pub history: Vec<Earlier>,
    /// What the app said the answers among them hold.
    pub marks: Vec<String>,
    conversation: Option<String>,
}

impl History {
    /// What was said before the message at `place`, in its conversation. A history that cannot be read, or a message
    /// that was deleted, gives nothing: the request goes on without it.
    pub(crate) fn told(&self, place: i64, lang: &str) -> Told {
        let read = self.store.read(|r| {
            let conversation = r.at(place)?.conversation;
            Ok((r.told(&conversation, place, READ)?, conversation))
        });
        let Ok((messages, conversation)) = read else { return Told::default() };
        let mut marks: Vec<String> = messages.iter().flat_map(|m| m.content.marks.iter().cloned()).collect();
        marks.sort();
        marks.dedup();
        Told { history: earlier(messages.iter().map(said), lang), marks, conversation: Some(conversation) }
    }

    /// Notes that `provider` is about to be told of the conversation. False: it was held with another one, or nobody can
    /// note it, so it is not told.
    pub(crate) fn sending(&self, told: &Told, provider: &Provider) -> bool {
        let Some(conversation) = &told.conversation else { return false };
        let receiver = receiver(provider);
        self.store.write(|w| w.send_to(conversation, &receiver)).map_err(|_: Error| ()).is_ok()
    }
}

fn said(message: &Message) -> Said<'_> {
    let content = &message.content;
    match (content.role, content.source) {
        (Role::User, _) => Said::Person(&content.text),
        (_, Source::Phone) => Said::Phone { action: content.action.as_deref().filter(|action| *action != NO_ACTION) },
        _ => Said::Model { text: &content.text, informed: content.informed },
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
