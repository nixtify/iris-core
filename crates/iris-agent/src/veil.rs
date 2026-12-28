//! Names, places and numbers the model does not get to read (`privacy` of a request).
//!
//! In the core everything is clear text. Only the copy of the messages that goes to the model has placeholders such as
//! `[Kontakt 1]` in it ([`around`]), and what comes back is turned into clear text before anything reads it: the answer,
//! its stream and the arguments of the tool calls. So no skill, no confirmation and no store ever sees a placeholder. A
//! placeholder nobody handed out stays as it is, and a tool call with one is refused ([`Veil::unresolved`]).
//!
//! The results of modules marked `plain_results` go out as they are (modules/README.md). This is some care, no
//! anonymisation: only what the phone names is hidden, and the words around a name can still tell who is meant.
//!
//! Hiding and showing again gives the same text, letter by letter: a passage the model quotes back is still found, and
//! "will" does not become "Will" because of a contact. Therefore each spelling has a placeholder of its own.

use crate::agent::room::{asked_for, origin, LOAD_MORE};
use crate::provider::{FunctionCall, Message, Reply, ToolCall};
use crate::select;
use crate::stream::TextSink;
use iris_core::actions::registry;
use iris_core::modules;
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

mod find;
mod spelling;

use find::{Finder, Kind};

const DE: &str = include_str!("../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../lang/agent/en.toml");

/// What the phone knows to be private. An unknown field is an error: a misspelt one would send names unhidden.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Privacy {
    pub contacts: Vec<String>,
    pub places: Vec<String>,
}

/// `[privacy]` of `lang/agent/<code>.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    contact: String,
    place: String,
    number: String,
    rule: String,
    endings: Vec<String>,
    small: Vec<String>,
}

struct Language {
    words: Words,
    /// Anything that looks like a placeholder, also a slightly wrong one or one in another language, into which a model
    /// can fall.
    like: Regex,
}

impl Language {
    fn word(&self, kind: Kind) -> &str {
        match kind {
            Kind::Contact => &self.words.contact,
            Kind::Place => &self.words.place,
            Kind::Number => &self.words.number,
        }
    }

    /// Whether `tail`, which begins with `[`, can still become a placeholder.
    fn begins(&self, tail: &str) -> bool {
        [Kind::Contact, Kind::Place, Kind::Number].into_iter().any(|kind| {
            let head = format!("[{} ", self.word(kind));
            head.starts_with(tail) || tail.strip_prefix(&head).is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
        })
    }
}

fn language(code: &str) -> &'static Language {
    static ALL: OnceLock<HashMap<&'static str, Language>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        #[derive(Deserialize)]
        struct File {
            privacy: Words,
        }
        let read = [("de", DE), ("en", EN)].map(|(code, source)| (code, toml::from_str::<File>(source).expect("[privacy] of lang/agent is valid").privacy));
        let names: Vec<String> = read.iter().flat_map(|(_, w)| [&w.contact, &w.place, &w.number]).map(|w| regex::escape(w)).collect();
        let like = Regex::new(&format!(r"(?i)\[\s*(?:{})\s*\d+\s*\]", names.join("|"))).expect("the placeholder words make a pattern");
        read.into_iter().map(|(code, words)| (code, Language { words, like: like.clone() })).collect()
    });
    all.get(code).unwrap_or_else(|| &all["en"])
}

/// What stands behind the placeholders of one turn.
pub(crate) struct Veil {
    language: &'static Language,
    finder: Finder,
    /// The placeholder of each hidden text.
    given: HashMap<(Kind, String), String>,
    /// The hidden text of each placeholder.
    behind: HashMap<String, String>,
}

impl Veil {
    pub fn new(privacy: &Privacy, lang: &str) -> Self {
        let language = language(lang);
        let finder = Finder::new(&privacy.contacts, &privacy.places, &language.words.small, &language.words.endings);
        Self { language, finder, given: HashMap::new(), behind: HashMap::new() }
    }

    /// What the model is told about placeholders: a part of the system instruction.
    pub fn rule(&self) -> &'static str {
        &self.language.words.rule
    }

    /// `text` with a placeholder for everything private in it, numbered in the order of their first appearance.
    pub fn hide(&mut self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for (range, kind) in self.finder.find(text) {
            out.push_str(&text[at..range.start]);
            out.push_str(self.placeholder(kind, &text[range.clone()]));
            at = range.end;
        }
        out.push_str(&text[at..]);
        out
    }

    fn placeholder(&mut self, kind: Kind, hidden: &str) -> &str {
        let next = 1 + self.given.keys().filter(|(k, _)| *k == kind).count();
        self.given.entry((kind, hidden.to_string())).or_insert_with(|| {
            let new = format!("[{} {next}]", self.language.word(kind));
            self.behind.insert(new.clone(), hidden.to_string());
            new
        })
    }

    /// The messages as the model gets them. The system instruction stays as it is: what is private in it was hidden when
    /// it was built.
    fn outgoing(&mut self, messages: &[Message]) -> Vec<Message> {
        // ids are unique within one reply only, and its results follow it
        let mut plain: Vec<&str> = Vec::new();
        let mut out = Vec::with_capacity(messages.len());
        for message in messages {
            out.push(match message {
                Message::System { .. } => message.clone(),
                Message::User { content } => Message::User { content: self.hide(content) },
                Message::Assistant { content, tool_calls } => {
                    plain = tool_calls.iter().filter(|c| plain_result(&c.function)).map(|c| c.id.as_str()).collect();
                    let calls = tool_calls.iter().map(|c| with_arguments(c, self.hide_json(&c.function.arguments))).collect();
                    Message::Assistant { content: content.as_deref().map(|t| self.hide(t)), tool_calls: calls }
                }
                Message::Tool { tool_call_id, .. } if plain.contains(&tool_call_id.as_str()) => message.clone(),
                Message::Tool { tool_call_id, content } => Message::Tool { tool_call_id: tool_call_id.clone(), content: self.hide_json(content) },
            });
        }
        out
    }

    /// Hides in the text values of a JSON text, never in its keys. What is no JSON is hidden as a whole.
    fn hide_json(&mut self, json: &str) -> String {
        match serde_json::from_str::<Value>(json) {
            Ok(value) => rewritten(json, value, &mut |t| self.hide(t)),
            Err(_) => self.hide(json),
        }
    }

    /// Hides in the text values of `value`, never in its keys.
    pub fn hide_values(&mut self, value: &mut Value) {
        change_texts(value, &mut |t| self.hide(t));
    }

    fn reader(&self) -> Reader {
        Reader { language: self.language, behind: self.behind.clone() }
    }

    /// Whether the arguments of a call, already in clear text, still hold something like a placeholder: the model made it
    /// up or changed it, and nobody knows who is meant.
    pub fn unresolved(&self, arguments: &str) -> bool {
        fn any(value: &Value, like: &Regex) -> bool {
            match value {
                Value::String(s) => like.is_match(s),
                Value::Array(a) => a.iter().any(|v| any(v, like)),
                Value::Object(o) => o.values().any(|v| any(v, like)),
                _ => false,
            }
        }
        serde_json::from_str(arguments).is_ok_and(|v| any(&v, &self.language.like))
    }
}

/// Turns what the model writes back into clear text.
#[derive(Clone)]
struct Reader {
    language: &'static Language,
    behind: HashMap<String, String>,
}

impl Reader {
    fn show(&self, text: &str) -> String {
        self.language.like.replace_all(text, |c: &regex::Captures| self.behind.get(&c[0]).cloned().unwrap_or_else(|| c[0].to_string())).into_owned()
    }

    fn reply(&self, reply: Reply) -> Reply {
        let call = |c: &ToolCall| {
            let arguments = &c.function.arguments;
            // what is no JSON is refused by the check anyway
            let shown = serde_json::from_str(arguments).map(|v| rewritten(arguments, v, &mut |t| self.show(t)));
            with_arguments(c, shown.unwrap_or_else(|_| arguments.clone()))
        };
        Reply { text: reply.text.map(|t| self.show(&t)), tool_calls: reply.tool_calls.iter().map(call).collect(), truncated: reply.truncated, usage: reply.usage }
    }

    /// The text so far without a placeholder that is only half there.
    fn settled<'a>(&self, text: &'a str) -> &'a str {
        match text.rfind('[') {
            Some(open) if self.language.begins(&text[open..]) => text[..open].trim_end(),
            _ => text,
        }
    }

    /// A sink for the model's text that hands clear text to `on_text`, each time only when there is something new.
    fn sink(self, on_text: TextSink) -> TextSink {
        let last = Mutex::new(String::new());
        Arc::new(move |text: &str| {
            let shown = self.show(self.settled(text));
            let mut last = last.lock().unwrap();
            if *last != shown {
                on_text(&shown);
                *last = shown;
            }
        })
    }
}

/// Asks the model with `ask`, which gets the messages to send and where the text goes. With a veil the model reads
/// placeholders, and the reply and its stream come back in clear text; without one nothing is changed.
pub(crate) fn around<E>(
    veil: Option<&mut Veil>,
    messages: &[Message],
    on_text: Option<TextSink>,
    ask: impl FnOnce(&[Message], Option<TextSink>) -> Result<Reply, E>,
) -> Result<Reply, E> {
    let Some(veil) = veil else { return ask(messages, on_text) };
    let hidden = veil.outgoing(messages);
    let reader = veil.reader();
    let reply = ask(&hidden, on_text.map(|sink| reader.clone().sink(sink)))?;
    Ok(reader.reply(reply))
}

/// Like [`around`], for a request whose one message from the user is `data` as JSON. Its text values are hidden first and
/// only then is it written: hidden as written text, the `\n` of a line break would stand against the name after it.
pub(crate) fn around_data<E>(veil: Option<&mut Veil>, system: String, mut data: Value, ask: impl FnOnce(&[Message]) -> Result<Reply, E>) -> Result<Reply, E> {
    let system = Message::System { content: system };
    let Some(veil) = veil else { return ask(&[system, Message::User { content: data.to_string() }]) };
    veil.hide_values(&mut data);
    let reply = ask(&[system, Message::User { content: data.to_string() }])?;
    Ok(veil.reader().reply(reply))
}

/// Whether the result of this call goes to the model as it is: its module says so, or it holds no data (`load_module`,
/// which answers with names of tools and guidance). The rest of a cut result is treated as its beginning was.
fn plain_result(call: &FunctionCall) -> bool {
    let id = (call.name == LOAD_MORE).then(|| asked_for(&call.arguments)).flatten();
    let function = id.as_deref().and_then(origin).unwrap_or(&call.name);
    let module = || modules::get(registry().by_name(function)?.family());
    function == select::LOAD || module().is_some_and(|m| m.plain_results)
}

fn with_arguments(call: &ToolCall, arguments: String) -> ToolCall {
    let mut call = call.clone();
    call.function.arguments = arguments;
    call
}

/// `value`, read from `json`, with `change` made to its text values; `json` itself when that changes nothing.
fn rewritten(json: &str, mut value: Value, change: &mut dyn FnMut(&str) -> String) -> String {
    if change_texts(&mut value, change) {
        value.to_string()
    } else {
        json.to_string()
    }
}

/// Makes `change` to every text value in `value`, never to a key. Whether that changed anything.
fn change_texts(value: &mut Value, change: &mut dyn FnMut(&str) -> String) -> bool {
    match value {
        Value::String(s) => {
            let new = change(s);
            let changed = new != *s;
            *s = new;
            changed
        }
        Value::Array(a) => a.iter_mut().fold(false, |changed, v| change_texts(v, change) | changed),
        Value::Object(o) => o.values_mut().fold(false, |changed, v| change_texts(v, change) | changed),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
