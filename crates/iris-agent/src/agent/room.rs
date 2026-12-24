//! The room the results of one turn have in the requests to the model ([`crate::budget`]). A result that is too large is
//! cut ([`crate::cut`]) and names in `load_more` what the model asks for with the tool of that name to read on. What was
//! cut off is kept for this turn only, also while the turn waits for the user.

use crate::budget::{bytes, RESULT, RESULTS, SMALLEST_RESULT};
use crate::cut::{self, Part};
use crate::days;
use iris_core::tool::{Risk, Tool};
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The function name of the tool that reads on, and the field that names the result it reads.
pub(crate) const LOAD_MORE: &str = "load_more";

const DE: &str = include_str!("../../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../../lang/agent/en.toml");

#[derive(Deserialize)]
struct Words {
    load_more: String,
    load_more_arg: String,
}

fn words(lang: &str) -> &'static Words {
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| HashMap::from([("de", toml::from_str(DE).expect("lang/agent/de.toml is valid")), ("en", toml::from_str(EN).expect("lang/agent/en.toml is valid"))]));
    all.get(lang).unwrap_or_else(|| &all["en"])
}

/// The function whose result `id` continues: `calendar_show` of `calendar_show_2`.
pub(crate) fn origin(id: &str) -> Option<&str> {
    id.rsplit_once('_').map(|(function, _)| function)
}

/// The id a `load_more` call asks for; `None` when the arguments are not `{"id": "…"}`.
pub(crate) fn asked_for(arguments: &str) -> Option<String> {
    serde_json::from_str::<Value>(arguments).ok()?.get("id")?.as_str().map(str::to_string)
}

#[derive(Default)]
pub(super) struct Room {
    /// Bytes of the results so far.
    used: usize,
    /// How many results were cut: each gets a number of its own.
    cut: usize,
    /// What the model has not read yet, by id.
    kept: Vec<(String, Map<String, Value>)>,
}

impl Room {
    fn left(&self) -> usize {
        bytes(RESULTS).saturating_sub(self.used)
    }

    /// What the model reads of `result`, which `function` returned.
    pub fn show(&mut self, function: &str, result: &Value) -> String {
        let room = self.left().clamp(bytes(SMALLEST_RESULT), bytes(RESULT));
        let text = result.to_string();
        let Some(fields) = result.as_object().filter(|_| text.len() > room) else {
            self.used += text.len();
            return text;
        };
        let id = format!("{function}_{}", self.cut + 1);
        let Part { shown, rest, .. } = cut::result(fields, room - named(&id));
        if rest.is_some() {
            self.cut += 1;
        }
        self.told(shown, rest, id)
    }

    /// The answer to a `load_more` call: the next part, with its dates named as if it stood alone.
    pub fn more(&mut self, arguments: &str, today: Date) -> String {
        let failed = |code: &str| json!({"ok": false, "error": code}).to_string();
        let Some(id) = asked_for(arguments) else { return failed("invalid") };
        let Some(at) = self.kept.iter().position(|(kept, _)| *kept == id) else { return failed("not_found") };
        let room = self.left().min(bytes(RESULT));
        if room < bytes(SMALLEST_RESULT) {
            return failed("no_room");
        }
        let rest = days::named(&Value::Object(self.kept[at].1.clone()), today);
        let ok = json!({"ok": true}).to_string().len();
        let Part { shown, rest, new } = cut::result(rest.as_object().expect("naming keeps the shape"), room - named(&id) - ok);
        if !new {
            if room < bytes(RESULT) {
                return failed("no_room");
            }
            // it will not fit later either
            self.kept.remove(at);
            return failed("too_long");
        }
        self.kept.remove(at);
        let mut answer = Map::from_iter([("ok".to_string(), json!(true))]);
        answer.extend(shown);
        self.told(answer, rest, id)
    }

    fn told(&mut self, mut shown: Map<String, Value>, rest: Option<Map<String, Value>>, id: String) -> String {
        if let Some(rest) = rest {
            shown.insert(LOAD_MORE.into(), json!(id));
            self.kept.push((id, rest));
        }
        let text = Value::Object(shown).to_string();
        self.used += text.len();
        text
    }

    /// The tool that reads on, as long as there is something to read. Its description says how to speak of a result that
    /// was cut, so a request without one does not pay for it.
    pub fn tool(&self, lang: &str) -> Option<Tool> {
        if self.kept.is_empty() {
            return None;
        }
        let w = words(lang);
        Some(Tool {
            name: LOAD_MORE.into(),
            id: LOAD_MORE.into(),
            description: w.load_more.clone(),
            parameters: json!({
                "type": "object",
                "properties": {"id": {"type": "string", "description": w.load_more_arg}},
                "required": ["id"],
                "additionalProperties": false,
            }),
            risk: Risk::Read,
            confirm: false,
        })
    }
}

/// The bytes of the field that names `id`.
fn named(id: &str) -> usize {
    LOAD_MORE.len() + id.len() + r#","":"""#.len()
}
