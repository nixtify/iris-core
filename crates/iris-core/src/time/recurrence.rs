//! When a repeating entry rings next. The Android app calculates the same (`LocalEntry.nextAfter`); the cases both must
//! agree on are in `tests/golden/recurrence.jsonl`.

use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use std::iter::successors;

/// The first time after `now` at which an entry rings that repeats by `repeat_code` (the form [`Repeat::code`] gives) and
/// whose current time is `due`. That is `due` itself while it is still ahead, on a day the repetition allows. A caller for whom
/// `due` is over, because it rang, passes a `now` that is not before it. `None` only when the entry does not repeat.
///
/// `at_time` is the time of day the entry was made for ("02:30"). `due` can differ from it: where the clocks skip 02:30 it is
/// 03:30 that day, and without the wish every later day would stay at 03:30. Empty or unreadable, the time of day of `due` counts.
///
/// `zone` is where the entry was made. The phone may not know it, since entries move to phones with an older list of
/// zones; then `phone_zone` counts, because a reminder must not end without a word.
///
/// [`Repeat::code`]: super::Repeat::code
pub fn next_occurrence(due: Timestamp, at_time: &str, repeat_code: &str, zone: &str, phone_zone: &TimeZone, now: Timestamp) -> Option<Timestamp> {
    let days: Vec<i8> = repeat_code.strip_prefix("days:").map(|d| d.split(',').filter_map(|x| x.parse().ok()).filter(|x| (1..=7).contains(x)).collect()).unwrap_or_default();
    if !matches!(repeat_code, "daily" | "weekdays" | "weekly") && days.is_empty() {
        return None;
    }
    let tz = TimeZone::get(zone).unwrap_or_else(|_| phone_zone.clone());
    let current = due.to_zoned(tz.clone());
    let time = at_time.parse::<Time>().unwrap_or(current.time());
    // a time the clocks skip comes that much later, one they show twice comes the first time
    let on = |day: Date| tz.to_ambiguous_zoned(day.to_datetime(time)).compatible().ok().map(|z| z.timestamp());
    // Skipped late in the evening, the time moves past midnight (Nuuk, 23:30): `due` then belongs to the day before.
    let day = current.date().yesterday().ok().filter(|before| on(*before) == Some(due)).unwrap_or(current.date());
    let fits = |date: Date| {
        let weekday = date.weekday().to_monday_one_offset();
        match repeat_code {
            "daily" => true,
            "weekdays" => weekday <= 5,
            "weekly" => date.weekday() == day.weekday(),
            _ => days.contains(&weekday),
        }
    };
    if due > now && fits(day) {
        return Some(due);
    }
    // from yesterday, whose time can lie after midnight, to the same weekday next week
    let start = day.tomorrow().ok()?.max(now.to_zoned(tz.clone()).date().yesterday().ok()?);
    successors(Some(start), |date| date.tomorrow().ok()).take(9).filter(|date| fits(*date)).filter_map(on).find(|at| *at > now)
}
