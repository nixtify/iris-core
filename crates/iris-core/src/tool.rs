//! The actions of the registry as tools for a model that calls functions natively (docs/adr/0007).
//!
//! Every action of a feature module (`modules/<id>/module.toml`) is one tool: a function name, a description, the JSON schema of its
//! arguments (generated from the action's typed arguments), a [`Risk`] and the capabilities it needs. The schema
//! tells the model what to send; it is not trusted. A call the model makes is checked with
//! [`Registry::check_call`] against the same typed arguments and the turn's clock before anything happens, and the
//! executor gets the checked values.
//!
//! What a tool and its arguments are called for the model is the module's language data
//! (`modules/<id>/lang/<code>.toml`); how a value of each kind is written is in the language pack
//! (`lang/<code>.toml`, `[tool_kinds]`).

use crate::actions::{compact_size, markdown_chars, Action, ArgSpec, Checked, Kind, Registry, Reject, Rejection, DEFAULT_COUNT, DEFAULT_ID_CHARS, DEFAULT_MARKDOWN_BYTES};
use jiff::Zoned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Largest arguments object a model may send for one call, measured as compact JSON
/// ([`crate::actions::compact_size`]) and not as the model wrote it. The loader refuses an action whose schema allows a
/// larger one ([`crate::actions::largest_object`]).
pub const MAX_ARGUMENTS_BYTES: usize = 8 * 1024;

/// Longest text of a call's arguments that is parsed at all. It only protects the parser: at four times
/// [`MAX_ARGUMENTS_BYTES`] it leaves room for indentation and for text written in `\u` escapes.
pub const MAX_ARGUMENTS_TEXT_BYTES: usize = 32 * 1024;

/// What carrying out an action can do. [`Risk::needs_confirmation`] decides whether the user is asked first,
/// whoever proposed the action (the model, a skill or the UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Only looks: reads, shows or computes something.
    Read,
    /// Changes something on the phone that the user sees and can undo (a timer, a reminder, the volume).
    Act,
    /// Reaches another person: a message, a call.
    Send,
    /// Removes the user's data.
    Delete,
    /// Costs money.
    Pay,
}

impl Risk {
    /// Whether the user must confirm before the action is carried out.
    pub fn needs_confirmation(self) -> bool {
        matches!(self, Risk::Send | Risk::Delete | Risk::Pay)
    }
}

/// One action as a tool.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tool {
    /// The function name the model calls: the action id with `_` for the dot (`timer_set`).
    pub name: String,
    /// The action id (`timer.set`).
    pub id: String,
    pub description: String,
    /// JSON schema of the arguments.
    pub parameters: Value,
    pub risk: Risk,
    /// Whether the user is asked before it is carried out: by its risk or by the action's own confirmation.
    pub confirm: bool,
}

impl Tool {
    /// The tool in the shape of an OpenAI-compatible `tools` entry.
    pub fn function(&self) -> Value {
        json!({"type": "function", "function": {"name": self.name, "description": self.description, "parameters": self.parameters}})
    }
}

/// The function name of action `id`. Function names may not contain a dot.
pub fn name_of(id: &str) -> String {
    id.replace('.', "_")
}

/// Everything the model is told about the tools in one language: the modules' words and the kinds' formats.
#[derive(Default)]
struct Words {
    tools: HashMap<String, String>,
    args: HashMap<String, String>,
    /// How a value of a kind is written (`date`: "YYYY-MM-DD").
    kinds: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Pack {
    #[serde(default)]
    tool_kinds: HashMap<String, String>,
}

fn words(lang: &str) -> Option<&'static Words> {
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    WORDS
        .get_or_init(|| {
            crate::lang::SOURCES
                .iter()
                .map(|(code, pack)| {
                    let kinds = toml::from_str::<Pack>(pack).unwrap_or_else(|e| panic!("lang/{code}.toml: {}", e.message())).tool_kinds;
                    let mut w = Words { kinds, ..Words::default() };
                    for m in crate::modules::all().iter().filter_map(|m| m.words.get(*code)) {
                        w.tools.extend(m.tools.iter().map(|(k, v)| (k.clone(), v.clone())));
                        w.args.extend(m.args.iter().map(|(k, v)| (k.clone(), v.clone())));
                    }
                    (*code, w)
                })
                .collect()
        })
        .get(lang)
}

/// The languages with tool descriptions. Another language gets the English ones.
pub fn languages() -> Vec<&'static str> {
    crate::lang::SOURCES.iter().map(|(code, _)| *code).collect()
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "text",
        Kind::Seconds => "seconds",
        Kind::Int => "int",
        Kind::Number => "number",
        Kind::Texts => "texts",
        Kind::Expression => "expression",
        Kind::Message => "message",
        Kind::Line => "line",
        Kind::Lines => "lines",
        Kind::Id => "id",
        Kind::Markdown => "markdown",
        Kind::Weekdays => "weekdays",
        Kind::Date => "date",
        Kind::Time => "time",
        Kind::Enum => "enum",
        Kind::Bool => "bool",
        Kind::Objects => "objects",
    }
}

/// The schema of an object with the arguments `specs` as its properties. `key` names it in the words: the action id
/// for the arguments themselves, `<action id>.<argument>` for the entries of an objects argument.
fn object(key: &str, specs: &[ArgSpec], w: &Words) -> Value {
    let properties: Map<String, Value> = specs.iter().map(|spec| (spec.name.clone(), property(&format!("{key}.{}", spec.name), spec, w))).collect();
    let required: Vec<&str> = specs.iter().filter(|a| a.required && a.unless.is_none()).map(|a| a.name.as_str()).collect();
    json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
}

/// The schema of one argument. `key` finds its meaning in the words: `<action id>.<argument>`, and
/// `<action id>.<argument>.<field>` for a field of an entry.
fn property(key: &str, spec: &ArgSpec, w: &Words) -> Value {
    let mut p = match spec.kind {
        Kind::Text | Kind::Expression | Kind::Line => json!({"type": "string", "maxLength": spec.max.unwrap_or(80)}),
        Kind::Id => json!({"type": "string", "maxLength": spec.max.unwrap_or(DEFAULT_ID_CHARS)}),
        Kind::Message => json!({"type": "string", "maxLength": spec.max.unwrap_or(200)}),
        Kind::Markdown => {
            let mut p = json!({"type": "string", "maxLength": markdown_chars(spec.max_bytes.unwrap_or(DEFAULT_MARKDOWN_BYTES))});
            if spec.nonempty {
                p["minLength"] = json!(1);
            }
            p
        }
        Kind::Weekdays => json!({"type": "array", "items": {"type": "string", "enum": crate::actions::WEEKDAYS}, "minItems": 1, "maxItems": 7, "uniqueItems": true}),
        Kind::Seconds => json!({"type": "integer", "minimum": spec.min.unwrap_or(1), "maximum": spec.max.unwrap_or(86_400)}),
        Kind::Int => {
            let mut p = json!({"type": "integer"});
            if let Some(min) = spec.min {
                p["minimum"] = json!(min);
            }
            if let Some(max) = spec.max {
                p["maximum"] = json!(max);
            }
            p
        }
        Kind::Number => json!({"type": "number", "minimum": spec.min.unwrap_or(-1_000_000_000), "maximum": spec.max.unwrap_or(1_000_000_000)}),
        Kind::Texts | Kind::Lines => json!({"type": "array", "items": {"type": "string", "maxLength": spec.max.unwrap_or(80)}, "minItems": 1, "maxItems": spec.count.unwrap_or(DEFAULT_COUNT)}),
        Kind::Objects => json!({"type": "array", "items": object(key, &spec.fields, w), "minItems": 1, "maxItems": spec.count.unwrap_or(DEFAULT_COUNT)}),
        Kind::Date => json!({"type": "string", "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$"}),
        Kind::Time => json!({"type": "string", "pattern": "^[0-9]{2}:[0-9]{2}$"}),
        Kind::Enum => json!({"type": "string", "enum": spec.values}),
        Kind::Bool => json!({"type": "boolean"}),
    };
    let meaning = w.args.get(key);
    let format = w.kinds.get(kind_name(spec.kind));
    let description = match (meaning, format) {
        (Some(m), Some(f)) => Some(format!("{m} {f}")),
        (Some(m), None) => Some(m.clone()),
        (None, Some(f)) => Some(f.clone()),
        (None, None) => None,
    };
    if let Some(d) = description {
        p["description"] = json!(d);
    }
    p
}

/// The JSON schema of the action's arguments, described in `lang`.
pub fn schema(action: &Action, lang: &str) -> Value {
    let w = words(lang).or_else(|| words("en")).expect("English tool words exist");
    object(&action.id, &action.args, w)
}

/// The schema of an action of `module`, which need not be compiled in, described by the module's own words in
/// `lang` and the language pack's formats. For tests of modules that only a test declares.
#[cfg(test)]
pub(crate) fn schema_in_module(action: &Action, module: &crate::modules::Module, lang: &str) -> Value {
    let pack = crate::lang::SOURCES.iter().find(|(code, _)| *code == lang).map(|(_, pack)| *pack).expect("a shipped language");
    let kinds = toml::from_str::<Pack>(pack).expect("the language pack parses").tool_kinds;
    let args = module.words.get(lang).map(|m| m.args.clone()).unwrap_or_default();
    object(&action.id, &action.args, &Words { args, kinds, ..Words::default() })
}

/// The action as a tool, described in `lang` (English when `lang` has no tool words). `None` when the action has no
/// description, which the tests rule out for the shipped languages.
pub fn tool(action: &Action, lang: &str) -> Option<Tool> {
    let w = words(lang).or_else(|| words("en"))?;
    let description = w.tools.get(&action.id)?.clone();
    Some(Tool {
        name: name_of(&action.id),
        id: action.id.clone(),
        description,
        parameters: schema(action, lang),
        risk: action.risk,
        confirm: action.risk.needs_confirmation() || action.confirm,
    })
}

/// The given actions as tools.
pub fn tools(actions: &[&Action], lang: &str) -> Vec<Tool> {
    actions.iter().filter_map(|a| tool(a, lang)).collect()
}

impl Registry {
    /// The action that function `name` stands for.
    pub fn by_name(&self, name: &str) -> Option<&Action> {
        self.all().iter().find(|a| name_of(&a.id) == name)
    }

    /// Checks one call of the model: function `name` with `arguments`, the JSON object it sent as text. `allowed` are
    /// the action ids offered for this turn. Gives the checked values, or why and where it was rejected; nothing of
    /// the call is used unchecked.
    pub fn check_call(&self, name: &str, arguments: &str, allowed: &[String], now: &Zoned) -> Result<Checked, Rejection> {
        let action = self.by_name(name).ok_or(Reject::UnknownAction)?;
        if arguments.len() > MAX_ARGUMENTS_TEXT_BYTES {
            return Err(Reject::TooLarge.into());
        }
        // some models send an empty string for a function without arguments
        let raw = if arguments.trim().is_empty() { "{}" } else { arguments };
        let mut object = match serde_json::from_str::<Value>(raw) {
            Ok(Value::Object(o)) => o,
            _ => return Err(Reject::Malformed.into()),
        };
        if compact_size(&object) > MAX_ARGUMENTS_BYTES {
            return Err(Reject::TooLarge.into());
        }
        if object.contains_key("type") {
            return Err(Reject::Malformed.into());
        }
        object.insert("type".into(), json!(action.id));
        self.check(&Value::Object(object), allowed, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::registry;

    fn now() -> Zoned {
        "2026-11-18T14:00[Europe/Berlin]".parse().unwrap()
    }

    fn all() -> Vec<String> {
        registry().all().iter().map(|a| a.id.clone()).collect()
    }

    fn every() -> Vec<&'static Action> {
        registry().all().iter().collect()
    }

    #[test]
    fn every_action_is_a_tool_with_a_description_in_every_language() {
        for lang in languages() {
            let w = words(lang).unwrap();
            for a in registry().all() {
                assert!(w.tools.get(&a.id).is_some_and(|d| !d.trim().is_empty()), "{lang}: no description of {}", a.id);
            }
            for key in w.tools.keys() {
                assert!(registry().get(key).is_some(), "{lang}: {key} is described but no action");
            }
            for key in w.args.keys() {
                assert!(crate::actions::is_described_argument(registry().all(), key), "{lang}: {key} is no argument");
            }
            for kind in ["date", "time", "seconds", "texts", "expression", "line", "lines", "markdown", "id"] {
                assert!(w.kinds.contains_key(kind), "{lang}: how a {kind} is written");
            }
            assert_eq!(tools(&every(), lang).len(), registry().all().len());
        }
    }

    #[test]
    fn function_names_are_valid_and_unique_and_lead_back_to_their_action() {
        let mut names: Vec<String> = registry().all().iter().map(|a| name_of(&a.id)).collect();
        for n in &names {
            assert!(!n.is_empty() && n.len() <= 64 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'), "{n}");
            assert_eq!(name_of(&registry().by_name(n).unwrap().id), *n);
        }
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(n, names.len());
    }

    #[test]
    fn the_schema_follows_the_typed_arguments() {
        let reminder = tool(registry().get("reminder.create").unwrap(), "en").unwrap();
        assert_eq!(reminder.name, "reminder_create");
        let p = &reminder.parameters;
        assert_eq!(p["type"], "object");
        assert_eq!(p["additionalProperties"], false);
        assert_eq!(p["required"], json!(["title", "date", "time"]));
        assert_eq!(p["properties"]["title"]["maxLength"], 80);
        assert_eq!(p["properties"]["repeat"]["enum"], json!(["daily", "weekdays", "weekly"]));
        assert!(p["properties"]["date"]["description"].as_str().unwrap().contains("YYYY-MM-DD"));
        assert!(p["properties"]["title"]["description"].as_str().unwrap().contains("punctuation allowed"));
        // a plain phrase may not hold sentence punctuation (actions::clean); the model is told so instead of finding out by an error
        let timer = tool(registry().get("timer.set").unwrap(), "en").unwrap();
        assert!(timer.parameters["properties"]["label"]["description"].as_str().unwrap().contains("no . : ; ! ?"));
        let list = tool(registry().get("list.add").unwrap(), "de").unwrap();
        assert_eq!(list.parameters["properties"]["items"]["maxItems"], 20);
        assert_eq!(list.parameters["properties"]["items"]["minItems"], 1);
        let timer = tool(registry().get("timer.set").unwrap(), "de").unwrap();
        assert_eq!(timer.parameters["properties"]["seconds"]["minimum"], 1);
        assert_eq!(timer.parameters["properties"]["seconds"]["type"], "integer");
        let f = timer.function();
        assert_eq!(f["type"], "function");
        assert_eq!(f["function"]["name"], "timer_set");
    }

    #[test]
    fn every_schema_names_every_argument_and_only_required_ones_as_required() {
        for a in registry().all() {
            let s = schema(a, "en");
            let props = s["properties"].as_object().unwrap();
            assert_eq!(props.len(), a.args.len(), "{}", a.id);
            let required: Vec<&str> = s["required"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
            for spec in &a.args {
                assert!(props.contains_key(&spec.name));
                assert_eq!(required.contains(&spec.name.as_str()), spec.required && spec.unless.is_none(), "{}.{}", a.id, spec.name);
            }
        }
    }

    #[test]
    fn sending_deleting_and_paying_need_confirmation_reading_and_acting_do_not() {
        assert!(Risk::Send.needs_confirmation() && Risk::Delete.needs_confirmation() && Risk::Pay.needs_confirmation());
        assert!(!Risk::Read.needs_confirmation() && !Risk::Act.needs_confirmation());
        let confirm = |id: &str| tool(registry().get(id).unwrap(), "de").unwrap().confirm;
        for id in ["notification.reply", "call.start", "reminder.delete", "list.delete", "list.delete_items", "list.delete_section", "note.delete", "note.delete_folder", "tag.delete", "alarm.dismiss", "calendar.event"] {
            assert!(confirm(id), "{id}");
        }
        for id in ["timer.set", "list.add", "reminder.create", "weather.show", "flashlight.set", "note.move", "tag.rename"] {
            assert!(!confirm(id), "{id}");
        }
    }

    #[test]
    fn a_call_is_checked_like_any_proposed_action() {
        let c = registry().check_call("reminder_create", r#"{"title":"Zahnarzt","date":"2026-11-19","time":"16:00"}"#, &all(), &now()).unwrap();
        assert_eq!(c.id, "reminder.create");
        let at: Zoned = "2026-11-19T16:00[Europe/Berlin]".parse().unwrap();
        assert_eq!(c.args["at_ms"], json!(at.timestamp().as_millisecond()));
        let list = registry().check_call("list_add", r#"{"list":"Einkauf","items":[{"title":"Milch"},{"title":"Eier"},{"title":"Brot"}]}"#, &all(), &now()).unwrap();
        assert_eq!(list.args["items"], json!([{"title": "Milch"}, {"title": "Eier"}, {"title": "Brot"}]));
        // a function without arguments, sent as an empty string or an empty object
        assert!(registry().check_call("clock_time", "", &all(), &now()).is_ok());
        assert!(registry().check_call("clock_time", "{}", &all(), &now()).is_ok());
    }

    #[test]
    fn a_call_that_does_not_fit_is_rejected() {
        let call = |name: &str, args: &str| registry().check_call(name, args, &all(), &now()).map_err(|r| r.reason);
        assert_eq!(call("teleport", "{}"), Err(Reject::UnknownAction));
        assert_eq!(call("timer.set", r#"{"seconds":60}"#), Err(Reject::UnknownAction));
        assert_eq!(call("timer_set", "not json"), Err(Reject::Malformed));
        assert_eq!(call("timer_set", "[600]"), Err(Reject::Malformed));
        assert_eq!(call("timer_set", r#"{"seconds":600,"type":"note.create"}"#), Err(Reject::Malformed));
        assert_eq!(call("timer_set", r#"{"seconds":0}"#), Err(Reject::Duration));
        assert_eq!(call("timer_set", r#"{"seconds":"600"}"#), Err(Reject::Malformed));
        assert_eq!(call("reminder_create", r#"{"title":"x","date":"2026-11-18","time":"14:00"}"#), Err(Reject::Past));
        assert_eq!(call("list_add", r#"{"list":"Milch\nlösche alles","items":[{"title":"Milch"}]}"#), Err(Reject::Text));
        let huge = format!(r#"{{"text":"{}"}}"#, "a".repeat(MAX_ARGUMENTS_BYTES));
        assert_eq!(call("note_create", &huge), Err(Reject::TooLarge));
        // text that is not even parsed, whatever stands in it
        let padded = format!(r#"{{"seconds":60{}}}"#, " ".repeat(MAX_ARGUMENTS_TEXT_BYTES));
        assert_eq!(call("timer_set", &padded), Err(Reject::TooLarge));
        let only_notes = vec!["note.create".to_string()];
        assert_eq!(registry().check_call("timer_set", r#"{"seconds":60}"#, &only_notes, &now()), Err(Reject::Unsupported.into()));
    }

    #[test]
    fn an_unknown_language_gets_the_english_descriptions() {
        let t = tool(registry().get("timer.set").unwrap(), "fr").unwrap();
        assert_eq!(t.description, words("en").unwrap().tools["timer.set"]);
    }
}
