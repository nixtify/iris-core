//! Bringing in the reminders from before the workspace: rows of the `entries` table.

use super::content::TITLE_MAX;
use crate::refusal::{Refusal, Result};
use crate::rows::columns;
use crate::text::repair_name;
use crate::workspace::{moment, Edit, Table};
use iris_core::{Entry, EntryKind};
use jiff::civil::Time;
use jiff::tz::TimeZone;
use jiff::Timestamp;

/// What has rung longer ago is left behind, as the app has cleared it up so far.
const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// An old reminder.
#[derive(Debug, Clone, Copy)]
pub struct Old<'a> {
    pub entry: &'a Entry,
    /// The time of day it was made for (`anchor_time`), empty in rows from before there was that column.
    pub at_time: &'a str,
}

/// Brings the reminders among `old` into the workspace, each under its old id, so that an alarm that is planned already
/// stays the same one, and with the very moment at which it rings next. Ids that exist are left alone, so a second run
/// adds nothing. Returns how many are new.
///
/// None that has still to ring is left out, whatever is wrong with it: a zone nobody knows stays, a repetition that cannot
/// be read becomes none, and one without a text gets the title `untitled`.
pub fn import(e: &mut Edit, old: &[Old], untitled: &str) -> Result<usize> {
    let mut added = 0;
    for Old { entry, at_time } in old.iter().filter(|old| old.entry.kind == EntryKind::Reminder) {
        let due = entry.due_at.unwrap_or(entry.created_at);
        let open = entry.pending && entry.due_at.is_some();
        if !open && due < e.now().saturating_sub(KEEP_MS) || e.get(Table::Reminder, &entry.id)?.is_some() {
            continue;
        }
        let title = repair_name(&entry.title, TITLE_MAX).or_else(|| repair_name(untitled, TITLE_MAX));
        let repeat = Some(entry.repeat.as_str()).filter(|code| is_repeat(code)).unwrap_or_default();
        let (date, time) = wish(e.zone(), &entry.zone, due, at_time, repeat).ok_or_else(|| Refusal::invalid("due_at"))?;
        // rows from version 1 of the table have no time of creation
        let created = if entry.created_at > 0 { entry.created_at } else { e.now() };
        e.insert_reminder(columns([
            ("id", entry.id.as_str().into()),
            ("title", title.ok_or_else(|| Refusal::invalid("untitled"))?.into()),
            ("date", date.into()),
            ("time", time.into()),
            ("zone", entry.zone.as_str().into()),
            ("repeat", repeat.into()),
            ("state", if open { "open" } else { "over" }.into()),
            ("next_at", due.into()),
            ("created_at", created.into()),
            ("modified_at", created.into()),
        ]))?;
        added += 1;
    }
    Ok(added)
}

/// The day and the time of day that led to `due`. They can differ from those of `due` where the clocks skip the time, late
/// in the evening even the day.
fn wish(here: &TimeZone, zone: &str, due: i64, at_time: &str, repeat: &str) -> Option<(String, String)> {
    let due = Timestamp::from_millisecond(due).ok()?;
    let local = due.to_zoned(TimeZone::get(zone).unwrap_or_else(|_| here.clone())).datetime();
    if let Ok(time) = at_time.parse::<Time>() {
        let time = text(time);
        let led_here = |date: &String| moment(date, &time, zone, here) == Some(due);
        let days = [Some(local.date()), local.date().yesterday().ok()].into_iter().flatten().map(|date| date.to_string());
        if let Some(date) = days.into_iter().find(led_here) {
            return Some((date, time));
        }
        // the later times go by it, whatever this one does
        if !repeat.is_empty() {
            return Some((local.date().to_string(), time));
        }
    }
    Some((local.date().to_string(), text(local.time())))
}

/// `HH:MM`, with seconds where there are any.
fn text(time: Time) -> String {
    let seconds = if time.second() == 0 { String::new() } else { format!(":{:02}", time.second()) };
    format!("{:02}:{:02}{seconds}", time.hour(), time.minute())
}

/// Whether the schema takes it for a repetition.
fn is_repeat(code: &str) -> bool {
    let days = |days: &str| days.starts_with(|c| ('1'..='7').contains(&c)) && days.chars().all(|c| c == ',' || ('1'..='7').contains(&c));
    matches!(code, "daily" | "weekdays" | "weekly") || code.strip_prefix("days:").is_some_and(days)
}
