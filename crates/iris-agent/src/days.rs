//! Which weekday a date in a tool's result is, and whether that is yesterday, today or tomorrow. A model that works
//! this out itself can get it wrong, so every result is read once on its way to the model ([`named`]) and each date
//! gets a field beside it: `"date": "2026-11-20", "day": "fri"`, `"at": "2026-11-19T16:00", "at_day": "thu tomorrow"`.
//!
//! The weekday is the code the tools' arguments use, and the date stays as it was: the model can copy it into the next
//! call. Skills and the phone send dates only (docs/AI_INTEGRATION.md).

use iris_core::actions::WEEKDAYS;
use jiff::civil::Date;
use serde_json::{Map, Value};

/// Fields that hold words, of a person or of another app. One that looks like a date is still only a name.
const WORDS: [&str; 28] = [
    "title", "text", "name", "label", "subject", "message", "question", "answer", "query", "expression", "place", "list", "calendar", "app", "contact", "artist",
    "teacher", "room", "kind", "from", "to", "episode", "info", "short", "folder", "path", "found", "tag",
];
/// An object with this field names its day already (`clock.date`).
const NAMED: &str = "weekday";
/// The end of a timer. It is nearly always today, which goes without saying.
const TIMER_END: &str = "ends_at";
/// What something was before a change: the old time, or the old title. Only a date with a time counts as a time.
const BEFORE: &str = "was";

/// `result` with the day beside every date in it, seen from `today`. In a list, entries with the same date in the same
/// field get it once, at the first: a week of homework would otherwise repeat it with every line. Naming twice changes
/// nothing, and the end of a list that was cut off gets the days its beginning took with it.
pub(crate) fn named(result: &Value, today: Date) -> Value {
    match result {
        Value::Array(items) => {
            let mut said = Vec::new();
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(match item {
                    Value::Object(fields) => object(fields, today, &mut said),
                    other => named(other, today),
                });
            }
            Value::Array(out)
        }
        Value::Object(fields) => object(fields, today, &mut Vec::new()),
        other => other.clone(),
    }
}

/// One object and what is in it. `said`: the fields and dates whose day the list around it has given so far.
fn object<'a>(fields: &'a Map<String, Value>, today: Date, said: &mut Vec<(&'a str, Date)>) -> Value {
    let mut out = Map::new();
    for (name, value) in fields {
        out.insert(name.clone(), named(value, today));
        let Some(date) = date_in(name, value).filter(|d| name != TIMER_END || *d != today) else { continue };
        let beside = if name == "date" { "day".to_string() } else { format!("{name}_day") };
        if fields.contains_key(NAMED) || said.contains(&(name.as_str(), date)) {
            continue;
        }
        said.push((name, date));
        if fields.contains_key(&beside) {
            continue;
        }
        out.insert(beside, Value::String(day(date, today)));
    }
    Value::Object(out)
}

/// The date a field holds: its whole value is a date (`2026-11-20`) or a local time (`2026-11-20T09:00`) that exists.
fn date_in(name: &str, value: &Value) -> Option<Date> {
    let text = value.as_str().filter(|_| !WORDS.contains(&name))?;
    let shape: String = text.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
    match shape.as_str() {
        "0000-00-00" if name != BEFORE => text.parse().ok(),
        "0000-00-00T00:00" => text.parse::<jiff::civil::DateTime>().ok().map(|at| at.date()),
        _ => None,
    }
}

/// `fri`, or `fri tomorrow` when the day is next to `today`.
fn day(date: Date, today: Date) -> String {
    let weekday = WEEKDAYS[date.weekday().to_monday_zero_offset() as usize];
    let near = [(today.yesterday(), "yesterday"), (Ok(today), "today"), (today.tomorrow(), "tomorrow")];
    match near.into_iter().find(|(d, _)| d.as_ref().is_ok_and(|d| *d == date)) {
        Some((_, word)) => format!("{weekday} {word}"),
        None => weekday.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use serde_json::json;

    /// Seen from Wednesday, 2026-11-18.
    fn seen(result: Value) -> Value {
        named(&result, date(2026, 11, 18))
    }

    #[test]
    fn a_date_and_a_time_get_their_day_beside_them_and_stay_as_they_are() {
        let event = seen(json!({"ok": true, "date": "2026-11-20", "start": "10:00", "title": "Zahnarzt"}));
        assert_eq!(event.to_string(), r#"{"ok":true,"date":"2026-11-20","day":"fri","start":"10:00","title":"Zahnarzt"}"#);
        assert_eq!(seen(json!({"title": "Müll", "at": "2026-11-19T16:00"})), json!({"title": "Müll", "at": "2026-11-19T16:00", "at_day": "thu tomorrow"}));
        assert_eq!(seen(json!({"due": "2026-11-18"})), json!({"due": "2026-11-18", "due_day": "wed today"}));
        assert_eq!(seen(json!({"due": "2026-11-17"})), json!({"due": "2026-11-17", "due_day": "tue yesterday"}));
        // the same weekday next week is not today
        assert_eq!(seen(json!({"due": "2026-11-25"})), json!({"due": "2026-11-25", "due_day": "wed"}));
    }

    #[test]
    fn dates_are_found_however_deep_they_are() {
        let week = json!({"days": [{"date": "2026-11-19", "lessons": [{"start": "08:00", "subject": "Mathe"}]}, {"date": "2026-11-20", "lessons": []}], "next": {"lesson": {"date": "2026-11-23"}}});
        let expected = json!({
            "days": [{"date": "2026-11-19", "day": "thu tomorrow", "lessons": [{"start": "08:00", "subject": "Mathe"}]}, {"date": "2026-11-20", "day": "fri", "lessons": []}],
            "next": {"lesson": {"date": "2026-11-23", "day": "mon"}},
        });
        assert_eq!(seen(week), expected);
    }

    #[test]
    fn a_list_says_the_day_of_the_same_date_once() {
        let homework = json!([{"due": "2026-11-19", "subject": "Mathe"}, {"due": "2026-11-19", "subject": "Deutsch"}, {"due": "2026-11-20", "subject": "Kunst"}, {"due": "2026-11-19", "subject": "Musik"}]);
        let expected = json!([
            {"due": "2026-11-19", "due_day": "thu tomorrow", "subject": "Mathe"},
            {"due": "2026-11-19", "subject": "Deutsch"},
            {"due": "2026-11-20", "due_day": "fri", "subject": "Kunst"},
            {"due": "2026-11-19", "subject": "Musik"},
        ]);
        assert_eq!(seen(homework.clone()), expected);
        // two lists do not know of each other
        assert_eq!(seen(json!({"open": homework, "done": homework})), json!({"open": expected, "done": expected}));
        // the time of day does not make it another date, another field does
        let changes = seen(json!([{"was": "2026-11-20T18:00", "now": "2026-11-20T19:00"}, {"was": "2026-11-20T20:00", "now": "2026-11-21T20:00"}]));
        assert_eq!(changes, json!([{"was": "2026-11-20T18:00", "was_day": "fri", "now": "2026-11-20T19:00", "now_day": "fri"}, {"was": "2026-11-20T20:00", "now": "2026-11-21T20:00", "now_day": "sat"}]));
    }

    #[test]
    fn the_end_of_a_list_gets_the_days_its_beginning_had() {
        let named = seen(json!([{"due": "2026-11-19", "n": 1}, {"due": "2026-11-19", "n": 2}, {"due": "2026-11-20", "n": 3}, {"due": "2026-11-19", "n": 4}]));
        assert_eq!(seen(named.clone()), named);
        let expected = json!([{"due": "2026-11-19", "due_day": "thu tomorrow", "n": 2}, {"due": "2026-11-20", "due_day": "fri", "n": 3}, {"due": "2026-11-19", "n": 4}]);
        let end = Value::Array(named.as_array().unwrap()[1..].to_vec());
        assert_eq!(seen(end), json!([{"due": "2026-11-19", "n": 2, "due_day": "thu tomorrow"}, expected[1], expected[2]]));
    }

    #[test]
    fn the_turn_of_the_year_is_a_day_like_any_other() {
        let eve = |d: &str| named(&json!({ "date": d }), date(2026, 12, 31))["day"].clone();
        assert_eq!([eve("2026-12-30"), eve("2026-12-31"), eve("2027-01-01"), eve("2027-01-02")], ["wed yesterday", "thu today", "fri tomorrow", "sat"]);
        assert_eq!(named(&json!({"date": "2026-12-31"}), date(2027, 1, 1))["day"], "thu yesterday");
        // 2028 is a leap year
        assert_eq!(named(&json!({"date": "2028-02-29"}), date(2028, 2, 28))["day"], "tue tomorrow");
    }

    #[test]
    fn words_stay_words_even_when_they_look_like_a_date() {
        for name in WORDS {
            let plain = json!({ name: "2026-11-20" });
            assert_eq!(seen(plain.clone()), plain, "{name}");
        }
        let plain = json!({"choices": ["2026-11-20"], "note": "Abgabe am 2026-11-20", "span": "2026-11-20/2026-11-22", "compact": "20261120", "utc": "2026-11-20T09:00:00Z", "id": 20261120, "none": null});
        assert_eq!(seen(plain.clone()), plain);
        // the old title of a renamed reminder, and the old time of a moved one
        let renamed = json!({"title": "Urlaub", "was": "2026-11-20"});
        assert_eq!(seen(renamed.clone()), renamed);
        assert_eq!(seen(json!({"title": "Urlaub", "was": "2026-11-20T09:00"}))["was_day"], "fri");
    }

    #[test]
    fn a_date_that_does_not_exist_is_left_alone() {
        let wrong = json!({"date": "2026-02-30", "at": "2026-13-01T09:00", "due": "2026-11-20T25:00"});
        assert_eq!(seen(wrong.clone()), wrong);
    }

    #[test]
    fn a_day_that_is_given_already_is_not_given_again() {
        for given in [json!({"date": "2026-11-18", "weekday": "wed"}), json!({"date": "2026-11-18", "day": "wed"}), json!({"at": "2026-11-18T09:00", "at_day": "wed"})] {
            assert_eq!(seen(given.clone()), given);
        }
    }

    #[test]
    fn a_timer_names_the_day_only_when_it_ends_on_another() {
        let today = json!({"ok": true, "seconds": 600, "ends_at": "2026-11-18T14:10"});
        assert_eq!(seen(today.clone()), today);
        assert_eq!(seen(json!({"ends_at": "2026-11-19T02:05"})), json!({"ends_at": "2026-11-19T02:05", "ends_at_day": "thu tomorrow"}));
    }
}
