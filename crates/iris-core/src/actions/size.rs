//! How large the arguments of a call can get within an action's schema, so that the loader refuses an action whose
//! schema allows a call that [`crate::tool::MAX_ARGUMENTS_BYTES`] would then turn away: the model is never told to
//! send more than it may.
//!
//! The bound is the compact JSON object (`{"name":value,...}`) with every argument and field present, every list at
//! its `count` and every value at its longest. The same compact form is what the limit is applied to
//! ([`compact_size`]), however the model wrote the call: indentation, `\u` escapes and `1.000` cost nothing.
//!
//! A character of text counts two bytes ([`BYTES_PER_CHAR`]): that covers a JSON escape of an ASCII character (`\"`,
//! `\n`) and the UTF-8 of Latin, Greek and Cyrillic letters such as ä or ß. So every call that keeps its schema and is
//! written in such characters fits. A call at its limits with many characters of three or four bytes (`„`, `€`, emoji)
//! can still be larger; it is turned away as [`super::Reject::TooLarge`].

use super::{ArgSpec, Kind, DEFAULT_COUNT, DEFAULT_ID_CHARS, DEFAULT_MARKDOWN_BYTES, WEEKDAYS};
use serde_json::{Map, Value};

/// Bytes one character of text may take in a call (see the module comment).
const BYTES_PER_CHAR: usize = 2;
/// The longest way to write an `f64` in JSON (`-1.7976931348623157e308`).
const NUMBER_BYTES: usize = 24;

/// How many characters a [`Kind::Markdown`] value of at most `max_bytes` holds for certain, at [`BYTES_PER_CHAR`] each
/// and without its quotes. The schema tells the model this number, because it cannot count bytes.
pub fn markdown_chars(max_bytes: usize) -> usize {
    max_bytes.saturating_sub(2) / BYTES_PER_CHAR
}

/// The size of `arguments` written as compact JSON.
pub fn compact_size(arguments: &Map<String, Value>) -> usize {
    serde_json::to_string(arguments).map_or(usize::MAX, |json| json.len())
}

/// The largest compact JSON object with the arguments `specs`.
pub fn largest_object(specs: &[ArgSpec]) -> usize {
    // `{}`, a comma between two members, and `"name":` per member
    let members: usize = specs.iter().map(|s| s.name.len() + 3 + largest_value(s)).sum();
    2 + specs.len().saturating_sub(1) + members
}

fn largest_value(spec: &ArgSpec) -> usize {
    let string = |chars: i64| 2 + chars.max(0) as usize * BYTES_PER_CHAR;
    let list = |count: usize, item: usize| 2 + count * item + count.saturating_sub(1);
    let digits = |n: i64| n.to_string().len();
    match spec.kind {
        Kind::Text | Kind::Expression | Kind::Line => string(spec.max.unwrap_or(80)),
        Kind::Id => string(spec.max.unwrap_or(DEFAULT_ID_CHARS)),
        Kind::Message => string(spec.max.unwrap_or(200)),
        Kind::Markdown => spec.max_bytes.unwrap_or(DEFAULT_MARKDOWN_BYTES),
        Kind::Texts | Kind::Lines => list(spec.count.unwrap_or(DEFAULT_COUNT), string(spec.max.unwrap_or(80))),
        Kind::Objects => list(spec.count.unwrap_or(DEFAULT_COUNT), largest_object(&spec.fields)),
        Kind::Seconds => digits(spec.max.unwrap_or(86_400)).max(digits(spec.min.unwrap_or(1))),
        Kind::Int => digits(spec.max.unwrap_or(i64::MAX)).max(digits(spec.min.unwrap_or(i64::MIN))),
        Kind::Number => NUMBER_BYTES,
        Kind::Weekdays => list(WEEKDAYS.len(), 5),
        Kind::Date => 12,
        Kind::Time => 7,
        Kind::Enum => 2 + spec.values.iter().map(|v| v.len()).max().unwrap_or(0),
        Kind::Bool => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spec(toml: &str) -> Vec<ArgSpec> {
        #[derive(serde::Deserialize)]
        struct File {
            args: Vec<ArgSpec>,
        }
        toml::from_str::<File>(toml).unwrap().args
    }

    #[test]
    fn the_bound_is_the_size_of_the_largest_call_written_compactly() {
        // at two bytes a character, an ASCII text at max is matched by the same number of escaped quotes
        let args = spec(
            r#"args = [
              { name = "title", kind = "text", max = 3 },
              { name = "on", kind = "bool" },
              { name = "days", kind = "weekdays" },
              { name = "repeat", kind = "enum", values = ["daily", "weekly"] },
              { name = "items", kind = "objects", count = 2, fields = [{ name = "n", kind = "int", min = -50, max = 7 }, { name = "at", kind = "time" }] },
            ]"#,
        );
        let largest = json!({
            "title": "\"\"\"",
            "on": false,
            "days": WEEKDAYS,
            "repeat": "weekly",
            "items": [{"n": -50, "at": "23:59"}, {"n": -50, "at": "23:59"}],
        });
        assert_eq!(largest_object(&args), largest.to_string().len());
        assert_eq!(largest_object(&[]), "{}".len());
    }

    #[test]
    fn a_number_is_bounded_by_the_longest_f64() {
        assert_eq!(json!(-f64::MIN_POSITIVE).to_string().len(), NUMBER_BYTES);
        for n in [-f64::MAX, 0.1 + 0.2, -1e-7, 123_456_789.123_456_78] {
            assert!(json!(n).to_string().len() <= NUMBER_BYTES, "{n}");
        }
    }
}
