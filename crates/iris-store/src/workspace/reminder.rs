//! When reminders ring. What a person sets is in [`crate::reminders`]; here is what follows from it, for every way a row
//! can change: by a tool, in the app, by an undo or by the yes to a draft. The rules are in `REMINDERS.md` of this crate.

use super::write::Writer;
use super::{step, Edit, Error, Now, Origin, Problem, Reader, Reason, Result, Row, Table, Workspace};
use iris_core::time::next_occurrence;
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde_json::Value;
use std::collections::BTreeSet;

/// The columns that say when a reminder rings, as far as a person sets that.
const WHEN: [&str; 6] = ["task_id", "date", "time", "zone", "offset_min", "repeat"];
const DUE: [&str; 3] = ["due_date", "due_time", "due_zone"];

/// What came of the ringing of a reminder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rang {
    /// Whether it was to ring then. It was not when it is gone, was moved or is done, or when this was reported before.
    pub counts: bool,
    /// When it rings next, in epoch milliseconds.
    pub next: Option<i64>,
}

/// When the reminder `row` rings next, in epoch milliseconds; `None` when it does not.
fn rings_at(row: &Row) -> Option<i64> {
    let planned = (row["state"] == "open").then(|| row["next_at"].as_i64()).flatten();
    let snoozed = row["snoozed_until"].as_i64().filter(|_| row["state"] != "held");
    planned.into_iter().chain(snoozed).min()
}

/// [`rings_at`] for a query on `reminder`.
pub(crate) fn rings_sql() -> &'static str {
    "CASE state WHEN 'open' THEN min(next_at, coalesce(snoozed_until, next_at)) WHEN 'over' THEN snoozed_until END"
}

pub(super) fn says_when(column: &str) -> bool {
    WHEN.contains(&column)
}

/// Whether a reminder that becomes `row` rings at another time for that. To be about something else, or to count from an
/// item what was a time before, makes no difference as long as the moment is the same.
pub(super) fn is_moved(reader: &Reader, old: &Row, row: &Row, now: &Now) -> Result<bool> {
    let differs = |c: &str| !super::table::same(&old[c], &row[c]);
    Ok(differs("repeat") || WHEN.iter().any(|c| differs(c)) && first(reader, old, now)? != first(reader, row, now)?)
}

/// The moment of a time on a day. Where the clocks skip it, it comes that much later. A zone this device does not know is
/// taken for its own, because a reminder must not end without a word.
pub(crate) fn moment(date: &str, time: &str, zone: &str, here: &TimeZone) -> Option<Timestamp> {
    let written = date.parse::<Date>().ok()?.to_datetime(time.parse::<Time>().ok()?);
    let zone = TimeZone::get(zone).unwrap_or_else(|_| here.clone());
    Some(zone.to_ambiguous_zoned(written).compatible().ok()?.timestamp())
}

/// The moment three columns say; `None` when they are empty.
fn moment_in(row: &Row, columns: [&str; 3], now: &Now) -> Option<Timestamp> {
    let [date, time, zone] = columns.map(|column| row.get(column).and_then(Value::as_str));
    moment(date?, time?, zone?, &now.zone)
}

/// The first time a reminder rings. `None` for one that hangs on the due time of an item without one.
pub(super) fn first(reader: &Reader, row: &Row, now: &Now) -> Result<Option<Timestamp>> {
    let Some(offset) = row.get("offset_min").and_then(Value::as_i64) else {
        let is_day = row.get("date").and_then(Value::as_str).is_some_and(|date| date.parse::<Date>().is_ok());
        let wrong = || Error::Invalid { rule: if is_day { "reminder.time" } else { "reminder.date" }.into() };
        return moment_in(row, ["date", "time", "zone"], now).map(Some).ok_or_else(wrong);
    };
    let task = row.get("task_id").and_then(Value::as_str).ok_or_else(|| Error::Invalid { rule: "reminder.offset_min".into() })?;
    let Some(task) = reader.get(Table::Task, task)? else {
        return Err(refused(reader, row, Reason::Missing { column: "task_id" })?);
    };
    Ok(moment_in(&task, DUE, now).and_then(|due| Timestamp::from_millisecond(due.as_millisecond().saturating_add(offset.saturating_mul(60_000))).ok()))
}

/// The first time after `after` that a reminder rings which repeats and whose current time is `due`.
fn next(row: &Row, due: Timestamp, after: i64, now: &Now) -> Option<i64> {
    let text = |column: &str| row.get(column).and_then(Value::as_str).unwrap_or_default();
    let after = Timestamp::from_millisecond(after).ok()?;
    Some(next_occurrence(due, text("time"), text("repeat"), text("zone"), &now.zone, after)?.as_millisecond())
}

/// Plans a reminder anew from what the person has set. One whose time is over does not ring.
pub(super) fn plan(reader: &Reader, row: &mut Row, now: &Now) -> Result<()> {
    let Some(first) = first(reader, row, now)? else { return Err(refused(reader, row, Reason::NoDueTime)?) };
    let at = next(row, first, now.ms, now).unwrap_or(first.as_millisecond());
    set_next(row, at, now);
    Ok(())
}

/// Brings a reminder that is as far as it was at `since`, in epoch milliseconds, in line with what became of its item since
/// then. The item knew nothing of it when it was gone, over or about something else. One that was made for an item already
/// done rings nevertheless.
///
/// `anew` is for one that has come further since and is to ring at another time again. Without a due time to count from,
/// [`super::check`] finds it.
pub(super) fn catch_up(writer: &mut Writer, id: &str, now: &Now, since: i64, anew: bool) -> Result<()> {
    let reader = writer.reader();
    let Some(mut row) = reader.get(Table::Reminder, id)? else { return Ok(()) };
    let was_held = row["state"] == "held";
    let first = first(&reader, &row, now)?;
    if anew && first.is_some() {
        plan(&reader, &mut row, now)?;
    } else if let Some(at) = first.map(Timestamp::as_millisecond).filter(|at| !row["offset_min"].is_null() && row["next_at"] != *at) {
        set_next(&mut row, at, now);
    }
    let task = row["task_id"].as_str().map(|task| reader.need(Table::Task, task)).transpose()?;
    match task.and_then(|task| task["completed_at"].as_i64()) {
        Some(done) if was_held || done > since => hold(&mut row),
        None if row["state"] == "held" => release(&mut row, now),
        _ => {}
    }
    writer.write(Table::Reminder, id, Some(&row))
}

fn refused(reader: &Reader, row: &Row, reason: Reason) -> Result<Error> {
    let (table, name) = (Table::Reminder, reader.name_of(Table::Reminder, row)?);
    Ok(Error::Refused(vec![Problem { table, id: table.id_of(row), name, reason }]))
}

fn set_next(row: &mut Row, at: i64, now: &Now) {
    row.insert("next_at".into(), at.into());
    row.insert("state".into(), if at > now.ms { "open" } else { "over" }.into());
    row.insert("snoozed_until".into(), Value::Null);
}

/// Keeps a reminder from ringing while its item is done. One that is over stays so.
fn hold(row: &mut Row) {
    if rings_at(row).is_some() {
        row.insert("state".into(), "held".into());
    }
}

/// Lets a reminder ring again whose item was done, as far as its time is still ahead.
pub(super) fn release(row: &mut Row, now: &Now) {
    let snoozed = row["snoozed_until"].clone();
    let at = row["next_at"].as_i64().unwrap_or_default();
    let ahead = if at > now.ms { None } else { Timestamp::from_millisecond(at).ok().and_then(|due| next(row, due, now.ms, now)) };
    set_next(row, ahead.unwrap_or(at), now);
    if snoozed.as_i64().is_some_and(|until| until > now.ms) {
        put_off(row, snoozed);
    }
}

/// Lets a reminder ring at `until`: once instead of its time, for one that repeats as well as at its next.
fn put_off(row: &mut Row, until: Value) {
    row.insert("snoozed_until".into(), until);
    if row["repeat"] == "" {
        row.insert("state".into(), "over".into());
    }
}

/// Goes on with the next time of a reminder that repeats, if the one that is planned is over by `by`. It counts also when
/// nobody has told that it rang.
fn advance(row: &mut Row, by: i64, now: &Now) {
    let Some(planned) = row["next_at"].as_i64().filter(|planned| row["state"] == "open" && *planned <= by) else { return };
    match Timestamp::from_millisecond(planned).ok().and_then(|due| next(row, due, now.ms.max(by), now)) {
        Some(next) => row.insert("next_at".into(), next.into()),
        None => row.insert("state".into(), "over".into()),
    };
}

/// How the items have changed.
pub(super) enum Way<'a> {
    /// By an edit.
    Edit,
    /// By lines of the journal, which speak of the reminders themselves as far as the step has changed those.
    Back {
        /// These are as they must be already.
        settled: &'a BTreeSet<String>,
        /// These are not, because they have come further since.
        gone_on: &'a BTreeSet<String>,
        /// When the lines were made, in epoch milliseconds.
        since: i64,
    },
}

impl Way<'_> {
    fn is_settled(&self, id: &str) -> bool {
        matches!(self, Way::Back { settled, .. } if settled.contains(id))
    }

    /// Whether a reminder waits when its item is done. One that the step has left alone was made for a done item, and rings.
    fn holds(&self, id: &str, row: &Row) -> bool {
        match self {
            Way::Edit => true,
            Way::Back { gone_on, since, .. } => gone_on.contains(id) || row["modified_at"].as_i64().is_some_and(|at| at > *since),
        }
    }
}

/// Brings the reminders of the items that `writer` has changed in line with them:
/// - An item that is done takes its reminders along, and one that is open again lets those ring that are still ahead.
/// - A reminder that hangs on the due time moves with it. When the item has no due time any more, it is deleted, or, on the
///   way of an undo, found by [`super::check`].
pub(super) fn follow(writer: &mut Writer, now: &Now, way: &Way) -> Result<()> {
    let reader = writer.reader();
    for (id, old) in writer.tasks() {
        let Some(task) = reader.get(Table::Task, &id)? else { continue };
        let (was_done, is_done) = (!old["completed_at"].is_null(), !task["completed_at"].is_null());
        let due_moved = DUE.iter().any(|column| old[*column] != task[*column]);
        if was_done == is_done && !due_moved {
            continue;
        }
        for id in reader.ids_where(Table::Reminder, "task_id", &id)?.into_iter().filter(|id| !way.is_settled(id)) {
            let mut row = reader.need(Table::Reminder, &id)?;
            let mut moved = false;
            if due_moved && !row["offset_min"].is_null() {
                match first(&reader, &row, now)? {
                    Some(at) => {
                        moved = row["next_at"] != at.as_millisecond();
                        if moved {
                            set_next(&mut row, at.as_millisecond(), now);
                        }
                    }
                    None if matches!(way, Way::Edit) => {
                        writer.write(Table::Reminder, &id, None)?;
                        continue;
                    }
                    None => continue,
                }
            }
            if is_done && (moved || !was_done && way.holds(&id, &row)) {
                hold(&mut row);
            } else if was_done && !is_done && row["state"] == "held" {
                release(&mut row, now);
            }
            writer.write(Table::Reminder, &id, Some(&row))?;
        }
    }
    Ok(())
}

/// The reminders that hang on the due time of an item without one, as far as the row `id` is involved.
pub(super) fn without_due(reader: &Reader, table: Table, id: &str) -> Result<Vec<String>> {
    let own = match table {
        Table::Task => "task.id",
        Table::Reminder => "reminder.id",
        _ => return Ok(Vec::new()),
    };
    let sql = format!("SELECT reminder.id FROM reminder JOIN task ON task.id = task_id WHERE offset_min IS NOT NULL AND due_time IS NULL AND {own} = ?1");
    reader.rows(&sql, [id], |r| r.get(0))
}

impl Edit<'_> {
    /// The zone of the device.
    pub(crate) fn zone(&self) -> &TimeZone {
        &self.at.zone
    }

    /// Adds a reminder from before the workspace, which has come as far as `row` says.
    pub(crate) fn insert_reminder(&mut self, row: Row) -> Result<String> {
        self.add(Table::Reminder, row)
    }

    /// Lets a reminder ring at `until`, in epoch milliseconds.
    pub(crate) fn snooze_reminder(&mut self, id: &str, until: i64) -> Result<()> {
        self.set_course(id, |row, now| {
            if row["state"] == "held" {
                release(row, now);
            }
            advance(row, now.ms, now);
            put_off(row, until.into());
        })
    }

    /// The person is done with what has rung or is to ring. One that repeats goes on with its next time.
    pub(crate) fn finish_reminder(&mut self, id: &str) -> Result<()> {
        self.set_course(id, |row, now| {
            advance(row, now.ms, now);
            row.insert("snoozed_until".into(), Value::Null);
            if row["repeat"] == "" {
                row.insert("state".into(), "over".into());
            }
        })
    }

    fn set_course(&mut self, id: &str, change: impl FnOnce(&mut Row, &Now)) -> Result<()> {
        self.require_inside(Table::Reminder, Some(id), &Row::new())?;
        self.reminders.insert(id.to_string());
        let mut row = self.need(Table::Reminder, id)?;
        change(&mut row, &self.at);
        self.writer.write(Table::Reminder, id, Some(&row))
    }
}

impl Workspace {
    /// The reminder `id` has rung for its time `at`: plans the next one and returns it. Several times that were missed are
    /// one, and reporting the same twice does no harm. This is a step of the system, which `entry.undo` never takes back
    /// and which is no obstacle for taking back others. It goes into the workspace also while a draft is open.
    pub fn rang(&self, id: &str, at: i64) -> Result<Rang> {
        let now = self.now();
        self.transact(|tx| {
            let Some(mut row) = Reader::new(tx).get(Table::Reminder, id)? else { return Ok(Rang { counts: false, next: None }) };
            let due = rings_at(&row);
            if due.is_none_or(|due| due > at) {
                return Ok(Rang { counts: false, next: due });
            }
            // it rang, so its time is over whatever the clock says now, and so is what else was missed until now
            let over = at.max(now.ms);
            if row["snoozed_until"].as_i64().is_some_and(|until| until <= over) {
                row.insert("snoozed_until".into(), Value::Null);
            }
            advance(&mut row, over, &now);
            let step = step::begin(tx, Origin::System, None, "", now.ms)?;
            Writer::new(tx, &step).write(Table::Reminder, id, Some(&row))?;
            step::end(tx, &step, now.ms)?;
            Ok(Rang { counts: true, next: rings_at(&row) })
        })
    }
}
