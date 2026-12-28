//! The checking of values: every argument, and every field of an entry of an [`Kind::Objects`] list, by the rules of its
//! kind.

use super::{objects, ArgSpec, Kind, Reject, Rejection, DEFAULT_COUNT, DEFAULT_ID_CHARS, DEFAULT_MARKDOWN_BYTES, WEEKDAYS};
use jiff::civil::{Date, Time};
use jiff::{ToSpan, Zoned};
use serde_json::{json, Map, Value};

const MAX_DAYS_AHEAD: i64 = 366;

/// Checks the values of `object` against `specs`: the arguments of an action, or the fields of one entry of a
/// [`Kind::Objects`] list. A key that is neither a spec nor in `ignore` is [`Reject::UnknownField`], a missing required
/// one [`Reject::MissingField`]; `null` counts as missing. Gives back the declared values only, each checked by its kind.
/// A value another one stands for ([`ArgSpec::unless`]) is left out. A rejection names the argument or field it is about.
pub(super) fn check_fields(specs: &[ArgSpec], object: &Map<String, Value>, ignore: &[&str], now: &Zoned) -> Result<Map<String, Value>, Rejection> {
    if let Some(unknown) = object.keys().find(|k| !ignore.contains(&k.as_str()) && !specs.iter().any(|s| s.name == **k)) {
        return Err(Rejection::from(Reject::UnknownField).in_field(unknown));
    }
    let mut values = Map::new();
    let given = |name: &String| object.get(name).is_some_and(|v| !v.is_null());
    for spec in specs.iter().filter(|s| !s.unless.as_ref().is_some_and(given)) {
        match object.get(&spec.name) {
            None | Some(Value::Null) if spec.required => return Err(Rejection::from(Reject::MissingField).in_field(&spec.name)),
            None | Some(Value::Null) => {}
            Some(raw) => {
                values.insert(spec.name.clone(), check_value(spec, raw, now).map_err(|r| r.in_field(&spec.name))?);
            }
        }
    }
    Ok(values)
}

/// A plain phrase ([`Kind::Text`]) that may reach a parser: no control characters and no sentence punctuation or
/// brackets, so that it can never carry a second command. A title is a [`Kind::Line`] and keeps its punctuation.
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

/// One line of content ([`Kind::Line`]): the text without the white space around it, `None` when nothing is left, when it
/// is longer than `max` characters or when it holds a control character or a line break.
fn line(text: &str, max: usize) -> Option<&str> {
    let t = text.trim();
    // U+2028 and U+2029 break a line but are no control characters
    let one_line = !t.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'));
    (one_line && !t.is_empty() && t.chars().count() <= max).then_some(t)
}

/// Markdown ([`Kind::Markdown`]) with `\n` as its only line break and nothing else changed. The size is that of the value
/// as it was sent, so that a call whose values keep their limits also keeps the limit of the whole call.
fn markdown(text: &str, max_bytes: usize) -> Result<String, Reject> {
    if json!(text).to_string().len() > max_bytes {
        return Err(Reject::TooLarge);
    }
    let text = text.replace("\r\n", "\n");
    if text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
        return Err(Reject::Text);
    }
    Ok(text)
}

/// A list of texts, each checked by `check` with the longest it may be. One that does not fit rejects the list.
fn list(spec: &ArgSpec, raw: &Value, check: impl Fn(&str, usize) -> Option<String>) -> Result<Value, Rejection> {
    let list = raw.as_array().ok_or(Reject::Malformed)?;
    if list.is_empty() || list.len() > spec.count.unwrap_or(DEFAULT_COUNT) {
        return Err(Reject::Count.into());
    }
    let max = spec.max.unwrap_or(80) as usize;
    let entry = |(i, item): (usize, &Value)| {
        let text = item.as_str().ok_or(Reject::Malformed).and_then(|t| check(t, max).ok_or(Reject::Text));
        text.map(Value::String).map_err(|r| Rejection::from(r).in_entry(i))
    };
    list.iter().enumerate().map(entry).collect()
}

/// Checks one value by the rules of its kind. A rejection names the entry when the value is a list and one entry of it
/// is at fault; the caller adds the argument's name.
fn check_value(spec: &ArgSpec, raw: &Value, now: &Zoned) -> Result<Value, Rejection> {
    match spec.kind {
        Kind::Text => {
            let text = raw.as_str().ok_or(Reject::Malformed)?;
            Ok(json!(clean(text, spec.max.unwrap_or(80) as usize).ok_or(Reject::Text)?))
        }
        Kind::Seconds => {
            let n = raw.as_i64().ok_or(Reject::Malformed)?;
            if n < spec.min.unwrap_or(1) || n > spec.max.unwrap_or(86_400) {
                return Err(Reject::Duration.into());
            }
            Ok(json!(n))
        }
        Kind::Int => {
            let n = raw.as_i64().ok_or(Reject::Malformed)?;
            if n < spec.min.unwrap_or(i64::MIN) || n > spec.max.unwrap_or(i64::MAX) {
                return Err(Reject::Number.into());
            }
            Ok(json!(n))
        }
        Kind::Texts => list(spec, raw, clean),
        Kind::Lines => list(spec, raw, |t, max| line(t, max).map(str::to_string)),
        Kind::Expression => {
            let t = raw.as_str().ok_or(Reject::Malformed)?.trim();
            let ok = !t.is_empty() && t.chars().count() <= spec.max.unwrap_or(80) as usize && t.chars().all(|c| c.is_ascii_digit() || " +-*/^().,%×÷".contains(c));
            if !ok {
                return Err(Reject::Text.into());
            }
            Ok(json!(t))
        }
        Kind::Message => {
            let text = raw.as_str().ok_or(Reject::Malformed)?;
            let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if joined.is_empty() || joined.chars().count() > spec.max.unwrap_or(200) as usize || joined.chars().any(char::is_control) {
                return Err(Reject::Text.into());
            }
            Ok(json!(joined))
        }
        Kind::Line => {
            let text = raw.as_str().ok_or(Reject::Malformed)?;
            Ok(json!(line(text, spec.max.unwrap_or(80) as usize).ok_or(Reject::Text)?))
        }
        Kind::Id => {
            let id = raw.as_str().ok_or(Reject::Malformed)?.trim();
            let one_word = !id.is_empty() && !id.chars().any(|c| c.is_whitespace() || c.is_control());
            if !one_word || id.chars().count() > spec.max.unwrap_or(DEFAULT_ID_CHARS) as usize {
                return Err(Reject::Text.into());
            }
            Ok(json!(id))
        }
        Kind::Markdown => {
            let text = raw.as_str().ok_or(Reject::Malformed)?;
            let text = markdown(text, spec.max_bytes.unwrap_or(DEFAULT_MARKDOWN_BYTES))?;
            if spec.nonempty && text.trim().is_empty() {
                return Err(Reject::Text.into());
            }
            Ok(json!(text))
        }
        Kind::Weekdays => {
            let list = raw.as_array().ok_or(Reject::Malformed)?;
            if list.is_empty() || list.len() > 7 {
                return Err(Reject::Malformed.into());
            }
            let mut out: Vec<&str> = Vec::with_capacity(list.len());
            for (i, day) in list.iter().enumerate() {
                let wrong = |reason: Reject| Rejection::from(reason).in_entry(i);
                let d = day.as_str().ok_or_else(|| wrong(Reject::Malformed))?;
                if !WEEKDAYS.contains(&d) {
                    return Err(wrong(Reject::Choice));
                }
                if out.contains(&d) {
                    return Err(wrong(Reject::Malformed));
                }
                out.push(d);
            }
            out.sort_by_key(|d| WEEKDAYS.iter().position(|w| w == d));
            Ok(json!(out))
        }
        Kind::Number => {
            let n = raw.as_f64().filter(|n| n.is_finite()).ok_or(Reject::Malformed)?;
            if n < spec.min.unwrap_or(-1_000_000_000) as f64 || n > spec.max.unwrap_or(1_000_000_000) as f64 {
                return Err(Reject::Number.into());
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
                Err(Reject::Choice.into())
            }
        }
        Kind::Time => {
            let s = raw.as_str().ok_or(Reject::Malformed)?;
            let shaped = s.len() == 5 && s.as_bytes()[2] == b':' && s.bytes().enumerate().all(|(i, b)| i == 2 || b.is_ascii_digit());
            if !shaped || s.parse::<Time>().is_err() {
                return Err(Reject::Time.into());
            }
            Ok(json!(s))
        }
        Kind::Date => {
            let s = raw.as_str().ok_or(Reject::Malformed)?;
            let shaped = s.len() == 10 && s.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
            if !shaped {
                return Err(Reject::Date.into());
            }
            let date = s.parse::<Date>().map_err(|_| Reject::Date)?;
            let today = now.date();
            if date < today {
                return Err(Reject::Past.into());
            }
            if date > today.checked_add(MAX_DAYS_AHEAD.days()).map_err(|_| Reject::Date)? {
                return Err(Reject::Date.into());
            }
            Ok(json!(s))
        }
    }
}

#[cfg(test)]
mod tests;
