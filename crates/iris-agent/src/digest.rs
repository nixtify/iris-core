//! The request after a conversation: the model sums it up and says to which topic it belongs. It answers with one tool
//! call, whose schema says what it has to say, and gets no other tool: it can neither do nor remember anything.

use crate::model::{level, ModelRef, Thinking};
use crate::provider::{complete, Options};
use crate::router::Difficulty;
use crate::shorten::shorten;
use crate::stored::Said;
use crate::tokens::estimate;
use crate::veil::{self, Privacy, Veil};
use crate::{Error, Result, Transport};
use iris_cloud::{HttpRequest, HttpResponse};
use iris_core::tool::{Risk, Tool};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::OnceLock;

/// All messages of the conversation together, in estimated tokens. What does not fit is left out in the middle: what it is
/// about stands at its beginning, and how it ended at its end.
pub const CONVERSATION: usize = 6_000;
/// One message. The rest of a longer one is cut off.
const MESSAGE: usize = 1_000;
/// So many messages from the beginning go along whatever comes after them.
const BEGINNING: usize = 2;
/// The summary of a conversation or of a topic, for reading and for keeping.
pub const SUMMARY: usize = 250;

const NAME: &str = "file_conversation";

const DE: &str = include_str!("../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../lang/agent/en.toml");

/// `[digest]` of `lang/agent/<code>.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    task: String,
    choose: String,
    fixed: String,
    tool: String,
    summary: String,
    topic: String,
    title: String,
    about: String,
}

fn words(lang: &str) -> &'static Words {
    #[derive(Deserialize)]
    struct File {
        digest: Words,
    }
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| [("de", DE), ("en", EN)].map(|(code, source)| (code, toml::from_str::<File>(source).expect("[digest] of lang/agent is valid").digest)).into());
    all.get(lang).unwrap_or_else(|| &all["en"])
}

/// A topic as the model reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct About<'a> {
    pub title: Option<&'a str>,
    pub summary: Option<&'a str>,
}

/// Where the conversation belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Belongs<'a> {
    /// To one of these topics or to a new one, as the model says.
    Choose(&'a [About<'a>]),
    /// To this one. `others` sum up its other conversations, for when it has no summary of its own.
    To { topic: About<'a>, others: &'a [&'a str] },
    /// To one the model does not get to know, so it only sums up the conversation.
    Untold,
}

/// What the model made of a conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Digest {
    pub summary: String,
    /// `None` for [`Belongs::Untold`].
    pub topic: Option<Topic>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topic {
    /// The index in [`Belongs::Choose`]; `None` for a new topic, or when there was no choice.
    pub index: Option<usize>,
    pub title: String,
    pub summary: String,
}

#[derive(Clone, Copy)]
pub struct Ask<'a> {
    pub model: &'a ModelRef,
    pub lang: &'a str,
    /// OpenRouter: only route to providers that do not keep or train on prompts.
    pub deny_data_collection: bool,
    /// The names the model must not read.
    pub privacy: Option<&'a Privacy>,
}

/// Why nothing was made of a conversation.
#[derive(Debug, PartialEq, Eq)]
pub enum Unmade {
    /// The model answered and nothing can be made of it.
    Unusable,
    /// The provider turned this very request down, such as for what stands in it. Another conversation may get through.
    Refused,
    /// There was no answer of the model: no network, no credit, no key, or the server failed.
    Unanswered(Error),
}

/// What the status of a response and the error made of it say.
fn unmade(status: u16, error: Error) -> Unmade {
    match status {
        400 | 413 | 422 => Unmade::Refused,
        200..=299 if matches!(error, Error::Protocol | Error::Limit) => Unmade::Unusable,
        _ => Unmade::Unanswered(error),
    }
}

/// Keeps the status of the last response; 0 while there was none.
struct Watch<'a> {
    inner: &'a dyn Transport,
    status: AtomicU16,
}

impl Transport for Watch<'_> {
    fn execute(&self, request: HttpRequest) -> iris_cloud::Result<HttpResponse> {
        let response = self.inner.execute(request)?;
        self.status.store(response.status, Ordering::Relaxed);
        Ok(response)
    }
}

/// Asks the model once about a conversation.
pub fn digest(transport: &dyn Transport, ask: &Ask, said: &[Said], belongs: &Belongs) -> std::result::Result<Digest, Unmade> {
    let watch = Watch { inner: transport, status: AtomicU16::new(0) };
    asked(&watch, ask, said, belongs).map_err(|error| unmade(watch.status.load(Ordering::Relaxed), error))
}

fn asked(transport: &Watch, ask: &Ask, said: &[Said], belongs: &Belongs) -> Result<Digest> {
    let words = words(ask.lang);
    let mut veil = ask.privacy.map(|p| Veil::new(p, ask.lang));
    let mut system = words.task.clone();
    match belongs {
        Belongs::Choose(_) => system = format!("{system}\n{}", words.choose),
        Belongs::To { .. } => system = format!("{system}\n{}", words.fixed),
        Belongs::Untold => {}
    }
    if let Some(veil) = &veil {
        system = format!("{system}\n{}", veil.rule());
    }
    let tools = [tool(words, belongs)];
    let options = Options {
        deny_data_collection: ask.deny_data_collection,
        reasoning: level(ask.model, &Thinking::Auto, Difficulty::Easy).reasoning,
        ..Options::default()
    };
    let reply = veil::around_data(veil.as_mut(), system, read(said, belongs), |messages| complete(transport, &ask.model.provider, &ask.model.model, messages, &tools, &options))?;
    let call = reply.tool_calls.iter().find(|call| call.function.name == NAME).ok_or(Error::Protocol)?;
    // a name nobody can put back must not stay in a title for good
    if veil.as_ref().is_some_and(|v| v.unresolved(&call.function.arguments)) {
        return Err(Error::Protocol);
    }
    answered(&call.function.arguments, belongs).ok_or(Error::Protocol)
}

/// What the model reads: data as JSON, so nothing that was said looks like a part of the task.
fn read(said: &[Said], belongs: &Belongs) -> Value {
    let about = |topic: &About| json!({"title": topic.title, "summary": topic.summary.map(|s| shorten(s, SUMMARY))});
    let mut read = json!({"conversation": conversation(said)});
    match belongs {
        Belongs::Choose(topics) => {
            let numbered = topics.iter().enumerate().map(|(n, topic)| {
                let mut topic = about(topic);
                topic["topic"] = json!(n + 1);
                topic
            });
            read["topics"] = numbered.collect();
        }
        Belongs::To { topic, others } => {
            read["topic"] = about(topic);
            if !others.is_empty() {
                read["topic"]["conversations"] = others.iter().map(|s| shorten(s, SUMMARY)).collect();
            }
        }
        Belongs::Untold => {}
    }
    read
}

/// The messages that fit into [`CONVERSATION`]: the first ones, how many are left out, and the last ones.
fn conversation(said: &[Said]) -> Vec<Value> {
    let all: Vec<Value> = said.iter().filter(|s| !s.is_empty()).map(line).collect();
    let size = |line: &Value| estimate(&line.to_string());
    let (beginning, rest) = all.split_at(all.len().min(BEGINNING));
    let mut room = CONVERSATION - beginning.iter().map(size).sum::<usize>().min(CONVERSATION);
    let end = rest.iter().rev().take_while(|line| {
        let fits = size(line) <= room;
        room = room.saturating_sub(size(line));
        fits
    });
    let left_out = rest.len() - end.count();
    let gap = (left_out > 0).then(|| json!({"left_out": left_out}));
    beginning.iter().cloned().chain(gap).chain(rest[left_out..].iter().cloned()).collect()
}

fn line(said: &Said) -> Value {
    match said {
        Said::Person(text) => json!({"user": shorten(text, MESSAGE)}),
        Said::Model { text, .. } => json!({"assistant": shorten(text, MESSAGE)}),
        Said::Phone { action } => json!({"answered_by_the_phone": action}),
    }
}

fn tool(words: &Words, belongs: &Belongs) -> Tool {
    let text = |description: &str| json!({"type": "string", "description": description});
    let mut properties = json!({"summary": text(&words.summary)});
    if let Belongs::Choose(topics) = belongs {
        properties["topic"] = json!({"type": "integer", "minimum": 0, "maximum": topics.len(), "description": words.topic});
    }
    if !matches!(belongs, Belongs::Untold) {
        properties["title"] = text(&words.title);
        properties["topic_summary"] = text(&words.about);
    }
    let required: Vec<&String> = properties.as_object().expect("an object").keys().collect();
    let parameters = json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false});
    Tool { name: NAME.into(), id: NAME.into(), description: words.tool.clone(), parameters, risk: Risk::Read, confirm: false }
}

/// The checked arguments of the call; `None` when something is missing or names a topic that is not there.
fn answered(arguments: &str, belongs: &Belongs) -> Option<Digest> {
    #[derive(Deserialize)]
    struct Arguments {
        summary: String,
        topic: Option<usize>,
        title: Option<String>,
        topic_summary: Option<String>,
    }
    let given: Arguments = serde_json::from_str(arguments).ok()?;
    let text = |text: &str| Some(shorten(text, SUMMARY)).filter(|t| !t.is_empty());
    let index = match belongs {
        Belongs::Untold => return Some(Digest { summary: text(&given.summary)?, topic: None }),
        Belongs::To { .. } => None,
        Belongs::Choose(topics) => match given.topic? {
            0 => None,
            n if n <= topics.len() => Some(n - 1),
            _ => return None,
        },
    };
    let title = given.title.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())?;
    Some(Digest { summary: text(&given.summary)?, topic: Some(Topic { index, title, summary: text(&given.topic_summary?)? }) })
}

#[cfg(test)]
mod tests;
