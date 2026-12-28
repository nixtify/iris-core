//! Cuts a tool's result to the room it has, so that it stays valid JSON and says what is missing.
//!
//! What stands beside a field says what became of it: `timers_left_out` and `timers_total` for a list that ends early,
//! `text_cut` for a text that does, or for a field with no room at all. A list loses whole entries from its end; an entry
//! is opened only when it is too large to ever be shown whole. Short values (`ok`, `error`, a title) come first, then the
//! smallest of the other fields, so that one long list does not push out everything beside it.
//!
//! What is missing comes back in the same shape ([`Part::rest`]) and can be cut again.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// A text of up to this many bytes is a value and never cut.
const SHORT: usize = 200;
/// An entry of a list of up to this many bytes is shown whole or not at all. It fits into the room of a full result even
/// inside other objects.
const WHOLE: usize = 4_000;
/// How many bytes of an entry's values are repeated with its rest, so that the model knows what it belongs to.
const REPEATED: usize = 400;
/// A name of up to this many letters is hidden only together with the rest of it.
const SHORT_NAME: usize = 2;
/// The least bytes of a text worth showing.
const LEAST_TEXT: usize = 40;

const LEFT_OUT: &str = "_left_out";
const TOTAL: &str = "_total";
const CUT: &str = "_cut";
/// Beside values that had no room: only in an object with very many of them.
const VALUES_CUT: &str = "cut";
/// How many entries a skill or the phone did not send at all (docs/AI_INTEGRATION.md).
const MORE: &str = "more";

/// A value cut to some room.
pub(crate) struct Part<T> {
    pub shown: T,
    pub rest: Option<T>,
    /// Something is shown that `rest` does not hold any more. Without it, asking for the rest would go on forever.
    pub new: bool,
}

/// `fields` in at most `room` bytes of JSON.
pub(crate) fn result(fields: &Map<String, Value>, room: usize) -> Part<Map<String, Value>> {
    if size(fields) <= room {
        return Part { shown: fields.clone(), rest: None, new: true };
    }
    object(fields, room, 0)
}

/// The bytes of `value` as JSON.
pub(crate) fn size(value: &impl serde::Serialize) -> usize {
    serde_json::to_string(value).map_or(usize::MAX, |s| s.len())
}

/// The bytes of a field with its comma.
fn field(name: &str, value: &Value) -> usize {
    size(&name) + size(value) + 2
}

fn is_value(value: &Value) -> bool {
    match value {
        Value::String(text) => text.len() <= SHORT,
        Value::Array(_) | Value::Object(_) => false,
        _ => true,
    }
}

/// The marks a field can need.
fn marks(name: &str, value: &Value) -> usize {
    let cut = field(&format!("{name}{CUT}"), &json!(true));
    match value {
        Value::Array(_) => cut + 2 * field(&format!("{name}{LEFT_OUT}"), &json!(u32::MAX)),
        _ => cut,
    }
}

/// Fields in the order of the object they come from.
#[derive(Default)]
struct Fields(BTreeMap<usize, Vec<(String, Value)>>);

impl Fields {
    fn add(&mut self, at: usize, name: impl Into<String>, value: Value) {
        self.0.entry(at).or_default().push((name.into(), value));
    }

    fn into_map(self) -> Map<String, Value> {
        self.0.into_values().flatten().collect()
    }
}

/// `repeated`: how many bytes of the values stand in the rest once more.
fn object(fields: &Map<String, Value>, room: usize, repeated: usize) -> Part<Map<String, Value>> {
    let (mut shown, mut rest, mut new) = (Fields::default(), Fields::default(), false);
    let (values, mut others): (Vec<_>, Vec<_>) = fields.iter().enumerate().partition(|(_, (_, v))| is_value(v));
    others.sort_by_key(|(_, (_, v))| size(v));
    let mut free = room.saturating_sub(2 + field(VALUES_CUT, &json!(true)));
    let mut reserved: usize = others.iter().map(|(_, (name, v))| marks(name, v)).sum();

    let (mut again, mut missing) = (repeated, false);
    for (at, (name, value)) in values {
        let needs = field(name, value);
        if needs > free.saturating_sub(reserved.min(free / 2)) {
            missing = true;
            rest.add(at, name, value.clone());
            continue;
        }
        free -= needs;
        shown.add(at, name, value.clone());
        if needs <= again {
            again -= needs;
            rest.add(at, name, value.clone());
        } else {
            // how long a list is stays with its rest
            new |= !name.ends_with(TOTAL);
        }
    }

    // whether the rest holds more than what it repeats
    let mut open = missing;
    for (at, (name, value)) in others {
        reserved -= marks(name, value);
        let mut left = free - reserved.min(free / 2);
        if field(name, value) <= left {
            free -= field(name, value);
            shown.add(at, name, value.clone());
            new = true;
            continue;
        }
        open = true;
        left = left.saturating_sub(marks(name, value) + field(name, &Value::Null));
        let mut added = Vec::new();
        let mut cut = json!({});
        match value {
            Value::Array(items) => {
                let part = list(items, left);
                let total = fields.get(&format!("{name}{TOTAL}")).filter(|t| t.is_u64()).cloned().unwrap_or_else(|| json!(total(fields, items)));
                let behind = part.rest.len() - usize::from(part.opened.is_some());
                if behind > 0 {
                    cut[format!("{name}{LEFT_OUT}")] = json!(behind);
                }
                cut[format!("{name}{TOTAL}")] = total.clone();
                if part.opened == Some(false) {
                    cut[format!("{name}{CUT}")] = json!(true);
                }
                if !part.shown.is_empty() {
                    added.push((name.clone(), Value::Array(part.shown)));
                    new = true;
                }
                rest.add(at, name, Value::Array(part.rest));
                rest.add(at, format!("{name}{TOTAL}"), total);
            }
            _ => match inside(value, left) {
                Some(part) => {
                    new |= part.new;
                    if !value.is_object() {
                        cut[format!("{name}{CUT}")] = json!(true);
                    }
                    added.push((name.clone(), part.shown));
                    rest.add(at, name, part.rest.unwrap_or_default());
                }
                None => {
                    cut[format!("{name}{CUT}")] = json!(true);
                    rest.add(at, name, value.clone());
                }
            },
        }
        if let Value::Object(cut) = cut {
            added.extend(cut);
        }
        let needs: usize = added.iter().map(|(n, v)| field(n, v)).sum();
        if needs > free {
            // no room even for the marks, so nothing of it is shown
            missing = true;
            continue;
        }
        free -= needs;
        added.into_iter().for_each(|(n, v)| shown.add(at, n, v));
    }
    if missing {
        shown.add(fields.len(), VALUES_CUT, json!(true));
    }
    Part { shown: shown.into_map(), rest: open.then(|| rest.into_map()), new }
}

/// How many entries there are. An object with one list says in `more` how many of them it does not hold.
fn total(fields: &Map<String, Value>, items: &[Value]) -> usize {
    let one = fields.values().filter(|v| v.is_array()).count() == 1;
    let more = fields.get(MORE).and_then(Value::as_u64).filter(|_| one).unwrap_or(0);
    items.len() + usize::try_from(more).unwrap_or(0)
}

/// What fits of a value that does not fit whole. `None`: nothing of it.
fn inside(value: &Value, room: usize) -> Option<Part<Value>> {
    match value {
        Value::Object(fields) => {
            let part = object(fields, room, REPEATED);
            let fits = size(&part.shown) <= room && !part.shown.is_empty();
            fits.then(|| Part { shown: Value::Object(part.shown), rest: part.rest.map(Value::Object), new: part.new })
        }
        Value::Array(items) => {
            let part = list(items, room);
            (!part.shown.is_empty()).then(|| Part { shown: Value::Array(part.shown), rest: Some(Value::Array(part.rest)), new: true })
        }
        Value::String(text) => {
            let (shown, rest) = split(text, room.saturating_sub(2))?;
            Some(Part { shown: json!(shown), rest: Some(json!(rest)), new: true })
        }
        _ => None,
    }
}

struct List {
    shown: Vec<Value>,
    rest: Vec<Value>,
    /// The only entry shown is the beginning of a very large one, and whether it says so itself.
    opened: Option<bool>,
}

fn list(items: &[Value], room: usize) -> List {
    let mut free = room.saturating_sub(2);
    let mut fit = 0;
    for item in items {
        let needs = size(item) + 1;
        if needs > free {
            break;
        }
        free -= needs;
        fit += 1;
    }
    let (shown, rest) = items.split_at(fit);
    if let ([], [first, behind @ ..]) = (shown, rest) {
        let part = if size(first) > WHOLE { inside(first, free.saturating_sub(1)) } else { None };
        if let Some(Part { shown, rest: Some(rest), new: true }) = part {
            let rest = std::iter::once(rest).chain(behind.iter().cloned()).collect();
            return List { shown: vec![shown], rest, opened: Some(first.is_object()) };
        }
    }
    List { shown: shown.to_vec(), rest: rest.to_vec(), opened: None }
}

/// The beginning of `text` in at most `room` bytes of JSON, up to the end of a word, and what follows. A phone number is
/// not taken apart, nor is a short word with a capital letter from its neighbours: it can be a name such as "Li Wu". Their
/// halves would not be recognised as private any more ([`crate::veil`]).
pub(crate) fn split(text: &str, room: usize) -> Option<(&str, &str)> {
    if room < LEAST_TEXT {
        return None;
    }
    let mut used = 0;
    let end = text.char_indices().find(|(_, c)| {
        used += escaped(*c);
        used > room
    });
    let end = end?.0;
    let number = |c: char| c.is_ascii_digit() || "+()/-.".contains(c);
    let apart = |at: &usize| {
        let (before, after) = (text[..*at].trim_end_matches([' ', '\t']), text[*at..].trim_start_matches([' ', '\t']));
        let name = |word: Option<&str>| word.is_some_and(|w| w.starts_with(char::is_uppercase) && w.chars().filter(|c| c.is_alphanumeric()).count() <= SHORT_NAME);
        let names = || name(before.split_whitespace().next_back()) || name(after.split_whitespace().next());
        !(before.ends_with(number) && after.starts_with(number)) && !names()
    };
    let word = |at: &usize| text[*at..].starts_with(char::is_whitespace) && !text[..*at].trim().is_empty();
    let places = || (1..=end).rev().filter(|at| text.is_char_boundary(*at));
    // the cheap question first: `apart` reads the words around a place, which without any space are the whole text
    let at = places().filter(word).find(apart).or_else(|| places().find(apart)).unwrap_or(end);
    Some((text[..at].trim_end(), text[at..].trim_start()))
}

/// The bytes of a character in a JSON text.
fn escaped(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        c if c < ' ' => 6,
        c => c.len_utf8(),
    }
}

#[cfg(test)]
mod tests;
