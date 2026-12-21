//! The registry of actions (the tools of the assistant, see [`crate::tool`]), and the checking of one action's arguments.
//!
//! The actions come from the feature modules (`modules/<id>/module.toml`, see [`crate::modules`]): every action has
//! an id, an executor (a core skill's [`crate::Skill::act`] or the host's `act`), the capabilities it needs and typed
//! arguments. [`Registry::check`] validates one proposed action against that schema and the turn's clock and gives
//! back the checked values; the executor receives those values as they are, never a sentence to read again.
//!
//! Which words describe an action to the assistant are the module's language data (`modules/<id>/lang/<code>.toml`).

mod objects;
mod size;

pub use objects::is_described_argument;
pub use size::largest_object;

use crate::host::{Capability, Host};
use jiff::civil::{Date, Time};
use jiff::{ToSpan, Zoned};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

const MAX_DAYS_AHEAD: i64 = 366;
/// How many entries a [`Kind::Texts`] or [`Kind::Objects`] list may have when its `count` does not say.
pub const DEFAULT_COUNT: usize = 20;
/// The values of [`Kind::Weekdays`], Monday first (ISO order).
pub const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
/// A moment must lie further ahead than this: the call is checked against the turn's clock and carried out a few
/// seconds later, and a moment that has passed by then would be understood as the next day's.
pub const MIN_LEAD_MS: i64 = 60_000;

/// Why an action was rejected (the `reason` code of a rejected proposal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    Malformed,
    UnknownAction,
    Text,
    Date,
    Time,
    Past,
    Duration,
    Number,
    Choice,
    Unsupported,
    /// An argument the action does not have, or a field an entry of a [`Kind::Objects`] list does not have.
    UnknownField,
    /// A required argument, or a required field of an entry, is missing (or `null`).
    MissingField,
    /// A list ([`Kind::Texts`], [`Kind::Objects`]) is empty or has more entries than its `count`.
    Count,
    /// The arguments of a call are larger than [`crate::tool::MAX_ARGUMENTS_BYTES`].
    TooLarge,
}

impl Reject {
    pub fn code(self) -> &'static str {
        match self {
            Reject::Malformed => "malformed",
            Reject::UnknownAction => "unknown_action",
            Reject::Text => "text",
            Reject::Date => "date",
            Reject::Time => "time",
            Reject::Past => "past",
            Reject::Duration => "duration",
            Reject::Number => "number",
            Reject::Choice => "choice",
            Reject::Unsupported => "unsupported",
            Reject::UnknownField => "unknown_field",
            Reject::MissingField => "missing_field",
            Reject::Count => "count",
            Reject::TooLarge => "too_large",
        }
    }
}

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
pub struct ArgSpec {
    pub name: String,
    pub kind: Kind,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub max: Option<i64>,
    #[serde(default)]
    pub min: Option<i64>,
    #[serde(default)]
    pub values: Vec<String>,
    /// `Texts` and `Objects`: how many entries at most.
    #[serde(default)]
    pub count: Option<usize>,
    /// `Objects`: the fields of one entry.
    #[serde(default)]
    pub fields: Vec<ArgSpec>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Action {
    pub id: String,
    /// `skill:<id>`, `core` (the engine itself, such as undo) or `host`.
    pub exec: String,
    #[serde(default)]
    pub need: Vec<Capability>,
    #[serde(default)]
    pub confirm: bool,
    /// What carrying it out can do (see [`crate::tool::Risk`]). Required, so no action is added without deciding it.
    pub risk: crate::tool::Risk,
    /// `[date argument, time argument, date optional]`.
    #[serde(default)]
    pub moment: Option<(String, String, bool)>,
    #[serde(default)]
    pub args: Vec<ArgSpec>,
    /// Where it runs: its module's profiles.
    #[serde(skip)]
    pub profiles: Vec<crate::modules::Profile>,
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
    /// A list of phrases (`Texts`).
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

    /// The actions the host can carry out now: made for its platform, and every capability they need is there.
    pub fn available(&self, host: &dyn Host) -> Vec<&Action> {
        let profile = host.profile();
        self.actions.iter().filter(|a| a.profiles.contains(&profile) && a.need.iter().all(|c| host.has(*c))).collect()
    }

    /// Checks the proposed action `value` (`{"type": id, ...arguments}`) against the schema. Unknown fields, missing
    /// required arguments, a wrong type or a value out of its range reject it. `allowed` are the ids on offer for this
    /// request; another action is `Unsupported`.
    pub fn check(&self, value: &Value, allowed: &[String], now: &Zoned) -> Result<Checked, Reject> {
        let object = value.as_object().ok_or(Reject::Malformed)?;
        let id = object.get("type").and_then(Value::as_str).ok_or(Reject::Malformed)?;
        let action = self.get(id).ok_or(Reject::UnknownAction)?;
        if !allowed.iter().any(|a| a == id) {
            return Err(Reject::Unsupported);
        }
        let mut args = check_fields(&action.args, object, &["type"], now)?;
        if let Some((date_name, time_name, date_optional)) = &action.moment {
            let time = args.get(time_name).and_then(Value::as_str).and_then(|t| t.parse::<Time>().ok()).ok_or(Reject::Time)?;
            let date = args.get(date_name).and_then(Value::as_str).and_then(|d| d.parse::<Date>().ok());
            match (date, date_optional) {
                (Some(date), _) => {
                    let at = date.at(time.hour(), time.minute(), 0, 0).to_zoned(now.time_zone().clone()).map_err(|_| Reject::Time)?;
                    let ms = at.timestamp().as_millisecond();
                    if ms <= now.timestamp().as_millisecond() + MIN_LEAD_MS {
                        return Err(Reject::Past);
                    }
                    args.insert("at_ms".into(), json!(ms));
                }
                (None, true) => {}
                (None, false) => return Err(Reject::Date),
            }
        }
        Ok(Checked { id: id.to_string(), args })
    }
}

/// Checks the values of `object` against `specs`: the arguments of an action, or the fields of one entry of a
/// [`Kind::Objects`] list. A key that is neither a spec nor in `ignore` is [`Reject::UnknownField`], a missing required
/// one [`Reject::MissingField`]; `null` counts as missing. Gives back the declared values only, each checked by its kind.
fn check_fields(specs: &[ArgSpec], object: &Map<String, Value>, ignore: &[&str], now: &Zoned) -> Result<Map<String, Value>, Reject> {
    if object.keys().any(|k| !ignore.contains(&k.as_str()) && !specs.iter().any(|s| s.name == *k)) {
        return Err(Reject::UnknownField);
    }
    let mut values = Map::new();
    for spec in specs {
        match object.get(&spec.name) {
            None | Some(Value::Null) if spec.required => return Err(Reject::MissingField),
            None | Some(Value::Null) => {}
            Some(raw) => {
                values.insert(spec.name.clone(), check_value(spec, raw, now)?);
            }
        }
    }
    Ok(values)
}

/// Text from the assistant that reaches a skill. It must be a plain phrase: no control characters and no sentence
/// punctuation or brackets, so that a title can never carry a second command.
pub fn clean(text: &str, max: usize) -> Option<String> {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = joined.trim_matches(|c| matches!(c, '"' | '“' | '”' | '„' | '\'' | ' ')).trim_end_matches(['.', '!', '?']).trim();
    if t.is_empty() || t.chars().count() > max {
        return None;
    }
    if t.chars().any(|c| c.is_control() || matches!(c, '.' | ';' | ':' | '!' | '?' | '<' | '>' | '{' | '}' | '[' | ']')) {
        return None;
    }
    Some(t.to_string())
}

fn check_value(spec: &ArgSpec, raw: &Value, now: &Zoned) -> Result<Value, Reject> {
    match spec.kind {
        Kind::Text => {
            let text = raw.as_str().ok_or(Reject::Malformed)?;
            Ok(json!(clean(text, spec.max.unwrap_or(80) as usize).ok_or(Reject::Text)?))
        }
        Kind::Seconds => {
            let n = raw.as_i64().ok_or(Reject::Malformed)?;
            if n < spec.min.unwrap_or(1) || n > spec.max.unwrap_or(86_400) {
                return Err(Reject::Duration);
            }
            Ok(json!(n))
        }
        Kind::Int => {
            let n = raw.as_i64().ok_or(Reject::Malformed)?;
            if n < spec.min.unwrap_or(i64::MIN) || n > spec.max.unwrap_or(i64::MAX) {
                return Err(Reject::Number);
            }
            Ok(json!(n))
        }
        Kind::Texts => {
            let list = raw.as_array().ok_or(Reject::Malformed)?;
            if list.is_empty() || list.len() > spec.count.unwrap_or(DEFAULT_COUNT) {
                return Err(Reject::Count);
            }
            let mut out = Vec::with_capacity(list.len());
            for item in list {
                out.push(json!(clean(item.as_str().ok_or(Reject::Malformed)?, spec.max.unwrap_or(80) as usize).ok_or(Reject::Text)?));
            }
            Ok(Value::Array(out))
        }
        Kind::Expression => {
            let t = raw.as_str().ok_or(Reject::Malformed)?.trim();
            let ok = !t.is_empty() && t.chars().count() <= spec.max.unwrap_or(80) as usize && t.chars().all(|c| c.is_ascii_digit() || " +-*/^().,%×÷".contains(c));
            if !ok {
                return Err(Reject::Text);
            }
            Ok(json!(t))
        }
        Kind::Message => {
            let text = raw.as_str().ok_or(Reject::Malformed)?;
            let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if joined.is_empty() || joined.chars().count() > spec.max.unwrap_or(200) as usize || joined.chars().any(char::is_control) {
                return Err(Reject::Text);
            }
            Ok(json!(joined))
        }
        Kind::Weekdays => {
            let list = raw.as_array().ok_or(Reject::Malformed)?;
            if list.is_empty() || list.len() > 7 {
                return Err(Reject::Malformed);
            }
            let mut out: Vec<&str> = Vec::with_capacity(list.len());
            for day in list {
                let d = day.as_str().ok_or(Reject::Malformed)?;
                if !WEEKDAYS.contains(&d) {
                    return Err(Reject::Choice);
                }
                if out.contains(&d) {
                    return Err(Reject::Malformed);
                }
                out.push(d);
            }
            out.sort_by_key(|d| WEEKDAYS.iter().position(|w| w == d));
            Ok(json!(out))
        }
        Kind::Number => {
            let n = raw.as_f64().filter(|n| n.is_finite()).ok_or(Reject::Malformed)?;
            if n < spec.min.unwrap_or(-1_000_000_000) as f64 || n > spec.max.unwrap_or(1_000_000_000) as f64 {
                return Err(Reject::Number);
            }
            Ok(json!(n))
        }
        Kind::Bool => Ok(json!(raw.as_bool().ok_or(Reject::Malformed)?)),
        Kind::Objects => objects::check(spec, raw, now),
        Kind::Enum => {
            let s = raw.as_str().ok_or(Reject::Malformed)?;
            if spec.values.iter().any(|v| v == s) {
                Ok(json!(s))
            } else {
                Err(Reject::Choice)
            }
        }
        Kind::Time => {
            let s = raw.as_str().ok_or(Reject::Malformed)?;
            let shaped = s.len() == 5 && s.as_bytes()[2] == b':' && s.bytes().enumerate().all(|(i, b)| i == 2 || b.is_ascii_digit());
            if !shaped || s.parse::<Time>().is_err() {
                return Err(Reject::Time);
            }
            Ok(json!(s))
        }
        Kind::Date => {
            let s = raw.as_str().ok_or(Reject::Malformed)?;
            let shaped = s.len() == 10 && s.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
            if !shaped {
                return Err(Reject::Date);
            }
            let date = s.parse::<Date>().map_err(|_| Reject::Date)?;
            let today = now.date();
            if date < today {
                return Err(Reject::Past);
            }
            if date > today.checked_add(MAX_DAYS_AHEAD.days()).map_err(|_| Reject::Date)? {
                return Err(Reject::Date);
            }
            Ok(json!(s))
        }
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

    fn check(v: Value) -> Result<Checked, Reject> {
        registry().check(&v, &all(), &now())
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
        assert_eq!(check(json!({"type":"note.add","text":"a; b"})), Err(Reject::Text));
        assert_eq!(check(json!({"type":"alarm.set","time":"7:00"})), Err(Reject::Time));
        assert_eq!(check(json!({"type":"flashlight.set","on":"yes"})), Err(Reject::Malformed));
    }

    #[test]
    fn an_action_that_is_not_on_offer_is_unsupported() {
        let only_notes = vec!["note.add".to_string()];
        assert_eq!(registry().check(&json!({"type":"timer.set","seconds":60}), &only_notes, &now()), Err(Reject::Unsupported));
        assert!(registry().check(&json!({"type":"note.add","text":"Milch"}), &only_notes, &now()).is_ok());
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
