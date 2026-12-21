//! The checking of values: every argument, and every field of an entry of an [`Kind::Objects`] list, by the rules of its
//! kind.

use super::{objects, ArgSpec, Kind, Reject, DEFAULT_COUNT, WEEKDAYS};
use jiff::civil::{Date, Time};
use jiff::{ToSpan, Zoned};
use serde_json::{json, Map, Value};

const MAX_DAYS_AHEAD: i64 = 366;

/// Checks the values of `object` against `specs`: the arguments of an action, or the fields of one entry of a
/// [`Kind::Objects`] list. A key that is neither a spec nor in `ignore` is [`Reject::UnknownField`], a missing required
/// one [`Reject::MissingField`]; `null` counts as missing. Gives back the declared values only, each checked by its kind.
pub(super) fn check_fields(specs: &[ArgSpec], object: &Map<String, Value>, ignore: &[&str], now: &Zoned) -> Result<Map<String, Value>, Reject> {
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
