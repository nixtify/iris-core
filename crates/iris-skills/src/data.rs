//! What the skills tell a language model: small JSON objects of facts (`Reply::with_data`), one shape for the same
//! thing in every skill. Times are local, `YYYY-MM-DDTHH:MM`, as the tools' own arguments and the app's lookups have
//! them; weekdays are the codes of the arguments (`mon`).

use iris_core::actions::WEEKDAYS;
use iris_core::{Cx, Entry, HostError};
use serde_json::{json, Map, Value};

/// The object without its fields that are null: a field that says nothing is not sent.
pub(crate) fn known(value: Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(fields.into_iter().filter(|(_, v)| !v.is_null()).collect::<Map<_, _>>()),
        other => other,
    }
}

/// An instant as the user's clock shows it: `2026-11-19T16:00`.
pub(crate) fn local(cx: &Cx, ms: i64) -> Option<String> {
    let at = jiff::Timestamp::from_millisecond(ms).ok()?.to_zoned(cx.now.time_zone().clone());
    Some(at.strftime("%Y-%m-%dT%H:%M").to_string())
}

/// A clock time without a date: `07:05`.
pub(crate) fn clock(hour: u8, minute: u8) -> String {
    format!("{hour:02}:{minute:02}")
}

/// The codes of ISO weekdays (Monday = 1).
pub(crate) fn weekdays(days: &[u8]) -> Vec<&'static str> {
    days.iter().filter_map(|d| WEEKDAYS.get(usize::from(*d).checked_sub(1)?).copied()).collect()
}

/// A reminder: `title`, `at`, and `repeat` or `days` as in the arguments of `reminder.create`.
pub(crate) fn reminder(cx: &Cx, entry: &Entry) -> Value {
    scheduled(cx, &entry.title, entry.due_at, &entry.repeat)
}

/// The same for something that is no entry of Iris (it went to the task app or the calendar). `repeat` is the stored form.
pub(crate) fn scheduled(cx: &Cx, title: &str, at_ms: Option<i64>, repeat: &str) -> Value {
    let days: Option<Vec<u8>> = repeat.strip_prefix("days:").map(|d| d.split(',').filter_map(|x| x.parse().ok()).collect());
    let plain = (days.is_none() && !repeat.is_empty()).then_some(repeat);
    known(json!({"title": title, "at": at_ms.and_then(|ms| local(cx, ms)), "repeat": plain, "days": days.map(|d| weekdays(&d))}))
}

/// Seconds left on a timer, a started second counted whole.
pub(crate) fn left_seconds(cx: &Cx, timer: &Entry) -> i64 {
    (timer.left_ms(cx.now_ms()) + 999) / 1000
}

/// Why the phone did not do it, in the codes the app's own actions use (docs/AI_INTEGRATION.md).
pub(crate) fn host_error(error: &HostError) -> &'static str {
    match error {
        HostError::Unavailable => "unavailable",
        HostError::Denied => "denied",
        HostError::Failed(_) => "failed",
    }
}

/// `object` with the fields of `more` added.
pub(crate) fn with(mut object: Value, more: Value) -> Value {
    if let (Value::Object(fields), Value::Object(more)) = (&mut object, known(more)) {
        fields.extend(more);
    }
    object
}

/// The key of a colour as the store has it: `none` takes the colour away.
pub(crate) fn color(name: &str) -> &str {
    if name == "none" { "" } else { name }
}
