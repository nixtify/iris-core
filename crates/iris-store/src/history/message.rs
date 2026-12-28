//! A message, and what of it is kept.

use super::words::words;
use super::{Error, Result};
use serde_json::Value;

/// Largest result that is kept, in bytes of its JSON.
pub const MAX_RESULT: usize = 64 * 1024;

/// Modules whose results are messages of other people. They did not agree to be kept, and neither did the person when
/// they asked what is new. What the model said about them stays.
const OTHERS: [&str; 1] = ["notification"];

/// The action with which the phone reads those messages out without a model: its whole answer is their wording. In the
/// answer to `notification.reply` stands what the person wrote, and that stays.
const READS_OUT: &str = "notification.read";

/// In place of an action, for an answer of the phone that comes from none: it did not understand, asks what was meant, or
/// says that something went wrong. It has to be said, so that an action somebody forgot is noticed.
pub const NO_ACTION: &str = "none";

words! {
    Role {
        User = "user",
        Assistant = "assistant",
        /// What an action gave back.
        Tool = "tool",
    }
}

words! {
    /// Who the message comes from.
    Source {
        Model = "model",
        /// The phone answered without a model, or carried out an action.
        Phone = "phone",
        Person = "person",
    }
}

words! {
    Completion {
        Complete = "complete",
        /// The person stopped it; `text` is what had come until then.
        Aborted = "aborted",
        Failed = "failed",
    }
}

words! {
    /// Why a result, or an answer of the phone, was not kept.
    Omitted {
        /// It holds messages of other people.
        Private = "private",
        /// It is larger than [`MAX_RESULT`], or nested too deeply to be read again.
        TooLarge = "too_large",
        /// It comes from a tool the core does not know, such as one of an MCP server. Nobody can tell whose words it holds.
        Foreign = "foreign",
    }
}

/// What a message says. Text is kept as the person saw it, without pseudonyms; what was sent to the provider, and keys
/// above all, have no place here.
#[derive(Debug, Clone, PartialEq)]
pub struct Content {
    pub role: Role,
    pub source: Source,
    /// Empty for [`Role::Tool`]: what the action gave back is in `result`. Kept empty when the phone read out messages of
    /// other people ([`Message::omitted`]).
    pub text: String,
    /// The calls the model made, for [`Role::Tool`] the one it answers. JSON the store does not look into.
    pub tool_calls: Option<Value>,
    /// The action, such as `weather.show`, that an answer of the phone or a result comes from. An answer needs one
    /// the core knows, or [`NO_ACTION`]; of a result with another name only the name is kept ([`Omitted::Foreign`]).
    pub action: Option<String>,
    /// The data a card was built from. Not everything is kept ([`Message::omitted`]).
    pub result: Option<Value>,
    /// Whether the chat shows it.
    pub shown: bool,
    /// For an answer or a question of Iris: whether it may repeat what was looked up, and so words of others. `None`:
    /// nobody knows, which counts as true. A question before an action is a message of its own with its own value.
    pub informed: Option<bool>,
    pub state: Completion,
    /// For an answer: the place of the message of the person that it answers. For a message of the person: the place of
    /// the question into whose work it was said.
    pub answers: Option<i64>,
    /// The line stays on the phone: no model reads this answer, or what it answers ([`super::Reader::told`]).
    pub local: bool,
    /// The host's own names for what an answer holds, given back with it. The store does not look into them.
    pub marks: Vec<String>,
}

impl Content {
    pub fn person(text: impl Into<String>) -> Self {
        Self::new(Role::User, Source::Person, text.into())
    }

    /// An answer or a question of the model.
    pub fn model(text: impl Into<String>, informed: bool) -> Self {
        Self { informed: Some(informed), ..Self::new(Role::Assistant, Source::Model, text.into()) }
    }

    /// An answer the phone gave without a model. The model gets to know its action and never its text. `action` is one the
    /// core knows, or [`NO_ACTION`].
    pub fn phone(text: impl Into<String>, action: impl Into<String>) -> Self {
        Self { action: Some(action.into()), ..Self::new(Role::Assistant, Source::Phone, text.into()) }
    }

    /// What an action gave back. Hidden, unless the chat shows a card for it.
    pub fn tool(action: impl Into<String>, result: Value) -> Self {
        Self { action: Some(action.into()), result: Some(result), shown: false, ..Self::new(Role::Tool, Source::Phone, String::new()) }
    }

    fn new(role: Role, source: Source, text: String) -> Self {
        let (tool_calls, action, result, informed, answers, marks) = (None, None, None, None, None, Vec::new());
        Self { role, source, text, tool_calls, action, result, shown: true, informed, state: Completion::Complete, answers, local: false, marks }
    }

    /// What is kept goes by the action alone ([`OTHERS`], [`READS_OUT`]). So an answer of the phone without one, or with a
    /// name the core does not know, is refused: it could be the messages of other people. A result with such a name is not
    /// refused but loses its content, because the call of the model must not stay without an answer. That a result has an
    /// action at all is a rule of the schema.
    pub(super) fn check_action(&self) -> Result<()> {
        let phone_answers = self.role == Role::Assistant && self.source == Source::Phone;
        let good = match self.action.as_deref() {
            None => !phone_answers,
            Some(NO_ACTION) => phone_answers && self.result.is_none(),
            Some(action) => known(action) || (self.role == Role::Tool && !action.is_empty()),
        };
        good.then_some(()).ok_or_else(|| Error::Invalid { rule: "message_action".into() })
    }

    /// The text and the result as they are kept, and why something of them is not.
    pub(super) fn kept(&self) -> (&str, Option<String>, Option<Omitted>) {
        if self.source == Source::Phone && self.action.as_deref() == Some(READS_OUT) {
            return ("", None, Some(Omitted::Private));
        }
        let (result, omitted) = self.kept_result();
        (&self.text, result, omitted)
    }

    fn kept_result(&self) -> (Option<String>, Option<Omitted>) {
        let Some(result) = &self.result else { return (None, None) };
        let action = self.action.as_deref().unwrap_or_default();
        if !known(action) {
            return (None, Some(Omitted::Foreign));
        }
        if action.split('.').next().is_some_and(|module| OTHERS.contains(&module)) {
            return (None, Some(Omitted::Private));
        }
        match text_of(result).filter(|json| json.len() <= MAX_RESULT) {
            Some(json) => (Some(json), None),
            None => (None, Some(Omitted::TooLarge)),
        }
    }
}

fn known(action: &str) -> bool {
    iris_core::actions::registry().get(action).is_some()
}

/// The JSON as text, if it can be read back: a value nested too deeply can be written and not read, and one such message
/// would block every page it is on.
pub(super) fn text_of(json: &Value) -> Option<String> {
    Some(json.to_string()).filter(|text| serde_json::from_str::<Value>(text).is_ok())
}

/// A message as it is kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub id: String,
    /// Its place in everything that was ever said: later messages have a higher one, and none is given twice. A page
    /// ends at one ([`super::Reader::page`]).
    pub place: i64,
    pub conversation: String,
    /// Its number in the conversation, from 1. A deleted message may leave a gap.
    pub seq: i64,
    /// In epoch milliseconds, by the clock of then.
    pub at: i64,
    pub content: Content,
    /// Why `content.result` is missing, or the text of an answer of the phone, although there was one.
    pub omitted: Option<Omitted>,
    /// For an answer the person interrupted: how many letters and digits of its text they heard ([`super::Writer::heard`]).
    /// `None`: all of it.
    pub heard: Option<usize>,
}
