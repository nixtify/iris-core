//! The registry of actions (the tools of the assistant, see [`crate::tool`]), and the checking of one action's arguments.
//!
//! The actions come from the feature modules (`modules/<id>/module.toml`, see [`crate::modules`]): every action has
//! an id, an executor (a core skill's [`crate::Skill::act`] or the host's `act`), the capabilities it needs and typed
//! arguments. [`Registry::check`] validates one proposed action against that schema and the turn's clock and gives
//! back the checked values; the executor receives those values as they are, never a sentence to read again.
//!
//! Which words describe an action to the assistant are the module's language data (`modules/<id>/lang/<code>.toml`).

mod objects;
mod rejection;
mod size;
mod values;

pub(crate) use objects::unless_problem;
pub use objects::is_described_argument;
pub use rejection::{Reject, Rejection};
pub use size::{compact_size, largest_object, markdown_chars};
pub use values::clean;

use crate::host::Capability;
use crate::modules::Profile;
use jiff::civil::{Date, Time};
use jiff::Zoned;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::sync::OnceLock;
use values::check_fields;

/// `max_bytes` of a [`Kind::Markdown`] argument that does not say: leaves a quarter of the largest call
/// ([`crate::tool::MAX_ARGUMENTS_BYTES`]) for the other arguments.
pub const DEFAULT_MARKDOWN_BYTES: usize = 6 * 1024;
/// How many entries a [`Kind::Texts`], [`Kind::Lines`] or [`Kind::Objects`] list may have when its `count` does not say.
pub const DEFAULT_COUNT: usize = 20;
/// `max` of a [`Kind::Id`] argument that does not say: more than any id is long.
pub const DEFAULT_ID_CHARS: i64 = 16;
/// The values of [`Kind::Weekdays`], Monday first (ISO order).
pub const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
/// A moment must lie further ahead than this: the call is checked against the turn's clock and carried out a few
/// seconds later, and a moment that has passed by then would be understood as the next day's.
pub const MIN_LEAD_MS: i64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Text,
    Seconds,
    Int,
    /// A decimal number within `min..=max`.
    Number,
    /// A list of plain phrases (each as `Text`, at most `count` of them, at least one).
    Texts,
    /// Arithmetic: digits, spaces and `+ - * / ^ ( ) . , %`, nothing else.
    Expression,
    /// Free text for another person or a service (a chat reply, a research question): sentence punctuation is kept,
    /// control characters and empty text are not. It never reaches a parser of Iris.
    Message,
    /// One line of content, such as a title or a name: any character but control characters and line breaks, at most
    /// `max` characters. White space around it is dropped. It is stored and shown, never read as a command, so
    /// punctuation stays.
    Line,
    /// A list of names (each as `Line`, at most `count` of them, at least one).
    Lines,
    /// Markdown of several lines, stored and shown like `Line`: `\r\n` becomes `\n`, nothing else changes, and it may be
    /// empty unless the argument is `nonempty`. Of the control characters only tabs and line breaks may stand in it. At most `max_bytes` long.
    Markdown,
    /// The short id of one thing, as an earlier result named it (`choices`): one word, at most `max` characters. Whether
    /// anything has that id is for the executor to say, not for the check.
    Id,
    /// Days of the week (`mon` … `sun`), each at most once, at least one.
    Weekdays,
    Date,
    Time,
    Enum,
    Bool,
    /// A list of entries, each an object of the argument's `fields` (at most `count` of them, at least one). A field
    /// has any other kind and is checked by that kind's rules; one level only, so a field is never `Objects`.
    Objects,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArgSpec {
    pub name: String,
    pub kind: Kind,
    #[serde(default)]
    pub required: bool,
    /// Another argument that says the same more exactly, such as the `id` beside a title. When a call gives that one, this
    /// one is neither needed nor looked at, whatever it says; `required` counts for a call without it.
    #[serde(default)]
    pub unless: Option<String>,
    #[serde(default)]
    pub max: Option<i64>,
    #[serde(default)]
    pub min: Option<i64>,
    /// `Markdown`: how many bytes the value may take in the call, as a compact JSON string with its quotes. Bytes and
    /// not characters, because an escape (`\n`, `\"`) doubles a character.
    #[serde(default)]
    pub max_bytes: Option<usize>,
    /// `Markdown`: something must stand in it, white space alone does not count.
    #[serde(default)]
    pub nonempty: bool,
    #[serde(default)]
    pub values: Vec<String>,
    /// `Texts`, `Lines` and `Objects`: how many entries at most.
    #[serde(default)]
    pub count: Option<usize>,
    /// `Objects`: the fields of one entry.
    #[serde(default)]
    pub fields: Vec<ArgSpec>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    /// `skill:<id>`, `core` (the engine itself, such as undo) or `host`.
    pub exec: String,
    #[serde(default)]
    pub need: Vec<Capability>,
    #[serde(default)]
    pub confirm: bool,
    /// The user confirms it once the model has read a result in the same turn: the wish may then come from the words
    /// of others (a notification, a web page) and not from the user. For what goes into every later request.
    #[serde(default)]
    pub confirm_after_results: bool,
    /// A change of the workspace that the user always sees before it counts: it is made in a draft, and the one question
    /// about the whole draft takes the place of a confirmation of its own ([`crate::Engine::set_previews`]).
    #[serde(default)]
    pub preview: bool,
    /// What carrying it out can do (see [`crate::tool::Risk`]). Required, so no action is added without deciding it.
    pub risk: crate::tool::Risk,
    /// `[date argument, time argument, date optional]`.
    #[serde(default)]
    pub moment: Option<(String, String, bool)>,
    #[serde(default)]
    pub args: Vec<ArgSpec>,
    /// Where it runs: its module's profiles.
    #[serde(skip)]
    pub profiles: Vec<Profile>,
}

impl Action {
    /// The family: the part of the id before the dot. Requests select tools by family.
    pub fn family(&self) -> &str {
        self.id.split('.').next().unwrap_or_default()
    }

    /// The skill that carries this action out, `None` for the host.
    pub fn skill(&self) -> Option<&str> {
        self.exec.strip_prefix("skill:")
    }
}

/// One action whose arguments were checked: the id, the values (only the declared arguments, normalised), and the
/// moment as a point in time when the action has one.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    pub id: String,
    pub args: Map<String, Value>,
    /// What the action is about, once that was looked up ([`crate::Engine::resolve`]): it is carried out on this and
    /// nothing else.
    pub target: Option<crate::Target>,
}

impl Checked {
    /// What the user is asked about: the arguments, and what is known of the target. Never its key.
    pub fn shown(&self) -> Map<String, Value> {
        let facts = self.target.iter().flat_map(|t| t.facts.clone());
        self.args.clone().into_iter().chain(facts).collect()
    }
}

/// The values of a checked action, as an executor reads them.
pub struct Args<'a>(pub &'a Map<String, Value>);

impl Args<'_> {
    pub fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name)?.as_str()
    }
    pub fn int(&self, name: &str) -> Option<i64> {
        self.0.get(name)?.as_i64()
    }
    /// A list of phrases or names (`Texts`, `Lines`).
    pub fn texts(&self, name: &str) -> Vec<String> {
        self.0.get(name).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
    }
    pub fn number(&self, name: &str) -> Option<f64> {
        self.0.get(name)?.as_f64()
    }
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.0.get(name)?.as_bool()
    }
    /// Days of the week as ISO numbers (Monday 1), from a [`Kind::Weekdays`] argument.
    pub fn weekdays(&self, name: &str) -> Vec<u8> {
        self.texts(name).iter().filter_map(|d| WEEKDAYS.iter().position(|w| w == d)).map(|i| i as u8 + 1).collect()
    }
    /// The moment in milliseconds (`at_ms`), set by the check for actions with a date and a time.
    pub fn at_ms(&self) -> Option<i64> {
        self.int("at_ms")
    }
}

pub fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| Registry { actions: crate::modules::all().iter().flat_map(|m| m.actions.iter().cloned()).collect() })
}

pub struct Registry {
    actions: Vec<Action>,
}

impl Registry {
    pub fn all(&self) -> &[Action] {
        &self.actions
    }

    pub fn get(&self, id: &str) -> Option<&Action> {
        self.actions.iter().find(|a| a.id == id)
    }

    /// The actions that can be carried out now: made for the platform `profile`, and `has` says yes to every capability
    /// they need.
    pub fn available(&self, profile: Profile, has: impl Fn(Capability) -> bool) -> Vec<&Action> {
        self.actions.iter().filter(|a| a.profiles.contains(&profile) && a.need.iter().all(|c| has(*c))).collect()
    }

    /// Checks the proposed action `value` (`{"type": id, ...arguments}`) against the schema. Unknown fields, missing
    /// required arguments, a wrong type or a value out of its range reject it. `allowed` are the ids on offer for this
    /// request; another action is `Unsupported`. The rejection names the argument or the field that did not fit.
    pub fn check(&self, value: &Value, allowed: &[String], now: &Zoned) -> Result<Checked, Rejection> {
        let object = value.as_object().ok_or(Reject::Malformed)?;
        let id = object.get("type").and_then(Value::as_str).ok_or(Reject::Malformed)?;
        let action = self.get(id).ok_or(Reject::UnknownAction)?;
        if !allowed.iter().any(|a| a == id) {
            return Err(Reject::Unsupported.into());
        }
        let mut args = check_fields(&action.args, object, &["type"], now)?;
        if let Some((date_name, time_name, date_optional)) = &action.moment {
            // a day before today is already refused as the date's fault, so a moment that has passed is the time's
            let wrong_time = |reason: Reject| Rejection::from(reason).in_field(time_name);
            let time = args.get(time_name).and_then(Value::as_str).and_then(|t| t.parse::<Time>().ok()).ok_or_else(|| wrong_time(Reject::Time))?;
            let date = args.get(date_name).and_then(Value::as_str).and_then(|d| d.parse::<Date>().ok());
            match (date, date_optional) {
                (Some(date), _) => {
                    let at = date.at(time.hour(), time.minute(), 0, 0).to_zoned(now.time_zone().clone()).map_err(|_| wrong_time(Reject::Time))?;
                    let ms = at.timestamp().as_millisecond();
                    if ms <= now.timestamp().as_millisecond() + MIN_LEAD_MS {
                        return Err(wrong_time(Reject::Past));
                    }
                    args.insert("at_ms".into(), json!(ms));
                }
                (None, true) => {}
                (None, false) => return Err(Rejection::from(Reject::Date).in_field(date_name)),
            }
        }
        Ok(Checked { id: id.to_string(), args, target: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Zoned {
        "2026-11-18T14:00[Europe/Berlin]".parse().unwrap()
    }

    fn all() -> Vec<String> {
        registry().all().iter().map(|a| a.id.clone()).collect()
    }

    /// The reason alone; where it stands is tested in `rejection`.
    fn check(v: Value) -> Result<Checked, Reject> {
        registry().check(&v, &all(), &now()).map_err(|r| r.reason)
    }

    #[test]
    fn the_registry_is_valid_and_every_action_names_a_known_executor() {
        for a in registry().all() {
            assert!(a.exec == "host" || a.exec == "core" || a.skill().is_some(), "{}", a.id);
            if let Some((date, time, _)) = &a.moment {
                assert!(a.args.iter().any(|x| &x.name == time), "{} has no {time}", a.id);
                assert!(a.args.iter().any(|x| &x.name == date) || a.moment.as_ref().is_some_and(|m| m.2), "{} has no {date}", a.id);
            }
        }
        let mut ids: Vec<&str> = registry().all().iter().map(|a| a.id.as_str()).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(n, ids.len(), "duplicate ids");
    }

    #[test]
    fn a_moment_becomes_one_point_in_time_on_the_turns_clock() {
        let c = check(json!({"type":"reminder.create","title":"Oma","date":"2026-11-19","time":"16:00"})).unwrap();
        let at: Zoned = "2026-11-19T16:00[Europe/Berlin]".parse().unwrap();
        assert_eq!(c.args["at_ms"], json!(at.timestamp().as_millisecond()));
        assert_eq!(c.args["title"], json!("Oma"));
    }

    #[test]
    fn what_does_not_fit_the_schema_is_rejected() {
        let past = json!({"type":"reminder.create","title":"x","date":"2026-11-18","time":"14:00"});
        assert_eq!(check(past), Err(Reject::Past));
        assert_eq!(check(json!({"type":"timer.set","seconds":0})), Err(Reject::Duration));
        assert_eq!(check(json!({"type":"timer.set","seconds":600,"extra":1})), Err(Reject::UnknownField));
        assert_eq!(check(json!({"type":"timer.set"})), Err(Reject::MissingField));
        assert_eq!(check(json!({"type":"timer.set","seconds":null})), Err(Reject::MissingField));
        assert_eq!(check(json!({"type":"list.add","list":"Einkauf","items":[]})), Err(Reject::Count));
        assert_eq!(check(json!({"type":"teleport"})), Err(Reject::UnknownAction));
        assert_eq!(check(json!({"type":"device.volume","change":"loud"})), Err(Reject::Choice));
        assert_eq!(check(json!({"type":"device.volume","change":"set","percent":101})), Err(Reject::Number));
        assert_eq!(check(json!({"type":"list.add","list":"a\nb","items":[{"title":"Milch"}]})), Err(Reject::Text));
        assert_eq!(check(json!({"type":"alarm.set","time":"7:00"})), Err(Reject::Time));
        assert_eq!(check(json!({"type":"flashlight.set","on":"yes"})), Err(Reject::Malformed));
    }

    #[test]
    fn an_action_that_is_not_on_offer_is_unsupported() {
        let only_notes = vec!["note.create".to_string()];
        assert_eq!(registry().check(&json!({"type":"timer.set","seconds":60}), &only_notes, &now()), Err(Reject::Unsupported.into()));
        assert!(registry().check(&json!({"type":"note.create","title":"Milch"}), &only_notes, &now()).is_ok());
    }

    #[test]
    fn a_message_keeps_its_punctuation_and_weekdays_come_in_order() {
        let c = check(json!({"type":"notification.reply","message":"Okay. Bin  gleich da!"})).unwrap();
        assert_eq!(c.args["message"], json!("Okay. Bin gleich da!"));
        assert_eq!(check(json!({"type":"notification.reply","message":"a\u{7}b"})), Err(Reject::Text));
        assert_eq!(check(json!({"type":"notification.reply","message":"   "})), Err(Reject::Text));
        let r = check(json!({"type":"reminder.create","title":"Sport","date":"2026-11-19","time":"18:00","days":["thu","mon"]})).unwrap();
        assert_eq!(r.args["days"], json!(["mon", "thu"]));
        assert_eq!(Args(&r.args).weekdays("days"), vec![1, 4]);
        assert_eq!(check(json!({"type":"reminder.create","title":"Sport","date":"2026-11-19","time":"18:00","days":["mon","mon"]})), Err(Reject::Malformed));
        assert_eq!(check(json!({"type":"reminder.create","title":"Sport","date":"2026-11-19","time":"18:00","days":["monday"]})), Err(Reject::Choice));
    }

    #[test]
    fn an_alarm_may_come_without_a_date() {
        let c = check(json!({"type":"alarm.set","time":"07:00"})).unwrap();
        assert!(c.args.get("at_ms").is_none());
    }
}
