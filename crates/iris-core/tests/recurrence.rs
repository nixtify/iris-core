//! When a repeating entry rings next, as the app calculates it too.
//!
//! `golden/recurrence.jsonl` was written from the app's `LocalEntry.nextAfter`, and the app's `RecurrenceCasesTest` reads
//! the same file, so a case changes on both sides or on neither. Where the app is wrong the case is below instead.

use iris_core::time::next_occurrence;
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    case: String,
    due: Timestamp,
    at_time: String,
    repeat: String,
    zone: String,
    phone: String,
    now: Timestamp,
    next: Option<Timestamp>,
}

impl Case {
    fn next(&self) -> Option<Timestamp> {
        next_occurrence(self.due, &self.at_time, &self.repeat, &self.zone, &TimeZone::get(&self.phone).unwrap(), self.now)
    }
}

#[test]
fn the_core_and_the_app_agree() {
    let cases: Vec<Case> = include_str!("golden/recurrence.jsonl").lines().map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"))).collect();
    assert!(cases.len() >= 200, "only {} cases", cases.len());
    let wrong: Vec<String> = cases.iter().filter(|c| c.next() != c.next).map(|c| format!("{}: {:?}, expected {:?}", c.case, c.next(), c.next)).collect();
    assert!(wrong.is_empty(), "{} of {} cases:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// The times an entry rings one after the other, from `due` on, in the words of its zone.
fn times(due: &str, at_time: &str, repeat: &str, zone: &str, count: usize) -> Vec<String> {
    let tz = TimeZone::get(zone).unwrap();
    let mut at: Timestamp = due.parse().unwrap();
    (0..count)
        .map(|_| {
            at = next_occurrence(at, at_time, repeat, zone, &TimeZone::UTC, at).unwrap();
            at.to_zoned(tz.clone()).strftime("%a %F %H:%M").to_string()
        })
        .collect()
}

#[test]
fn the_wished_time_comes_back_after_the_clocks_went_forward() {
    assert_eq!(times("2026-03-27T02:30+01:00", "02:30", "daily", "Europe/Berlin", 3), ["Sat 2026-03-28 02:30", "Sun 2026-03-29 03:30", "Mon 2026-03-30 02:30"]);
}

/// Nuuk goes from 23:00 to midnight on a Saturday, so 23:30 of that day is 00:30 on Sunday. The app takes Sunday for the day
/// that was meant.
#[test]
fn a_time_moved_past_midnight_still_belongs_to_its_day() {
    let nuuk = |repeat, count| times("2026-03-21T23:30-02:00", "23:30", repeat, "America/Nuuk", count);
    assert_eq!(nuuk("weekly", 2), ["Sun 2026-03-29 00:30", "Sat 2026-04-04 23:30"]);
    assert_eq!(nuuk("days:6", 2), ["Sun 2026-03-29 00:30", "Sat 2026-04-04 23:30"]);
    assert_eq!(nuuk("daily", 9)[5..], ["Fri 2026-03-27 23:30", "Sun 2026-03-29 00:30", "Sun 2026-03-29 23:30", "Mon 2026-03-30 23:30"]);
    // asked between midnight and 00:30, after a week without the phone
    let (due, now) = ("2026-03-21T23:30-02:00".parse().unwrap(), "2026-03-29T00:10-01:00".parse().unwrap());
    assert_eq!(next_occurrence(due, "23:30", "weekly", "America/Nuuk", &TimeZone::UTC, now), Some("2026-03-29T00:30-01:00".parse().unwrap()));
}

/// The app looks for the weekday day by day and takes the moved time of the clock change along: 03:41.
#[test]
fn a_clock_change_on_the_way_to_the_weekday_does_not_move_the_time() {
    let (due, now) = ("2026-03-04T02:41-05:00".parse().unwrap(), "2026-03-05T06:49-05:00".parse().unwrap());
    assert_eq!(next_occurrence(due, "02:41", "weekly", "America/New_York", &TimeZone::UTC, now), Some("2026-03-11T02:41-04:00".parse().unwrap()));
}
