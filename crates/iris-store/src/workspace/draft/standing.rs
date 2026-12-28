//! Reminders do not wait for the yes: they are for a certain time, and a preview may stay open for hours. What the step
//! of a draft sets or changes in them stands in the workspace at once, like a timer, and in the draft as well, where the
//! rest of the step goes on with it. Only their deletion waits.
//!
//! The workspace may lack what a reminder in the draft is about: a list that only the draft has, or the time an item is
//! due. There the reminder stands without it, under the same name and for the same moment, until the yes brings both.

use super::{by_hand, merged, record, scope, DraftFault, DraftState, Named};
use crate::workspace::journal::{self, Entry, MODIFIED};
use crate::workspace::reminder::{self, says_when};
use crate::workspace::replay::changed_since;
use crate::workspace::write::Writer;
use crate::workspace::{step, Copy, Edit, Error, Now, Reader, Result, Row, Table, Workspace};
use jiff::Timestamp;
use rusqlite::Connection;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The columns that say what a reminder is about.
pub(super) const ABOUT: [&str; 3] = ["task_id", "list_id", "note_id"];

/// What the step has made of one reminder in the workspace.
pub(super) struct Standing {
    pub id: String,
    pub name: String,
    /// As it is there now. The person may have deleted it since. Then that is the last word, and nothing the draft has of
    /// it counts.
    pub stands: Option<Row>,
    /// As it was before the step: the columns that differ, `None` for a new one.
    pub was: Option<Row>,
    /// As the step has left it: the columns that differ, or all of a new one.
    pub now: Row,
}

/// Every reminder that `step` has set in the workspace.
pub(super) fn of(conn: &Connection, step: &str) -> Result<Vec<Standing>> {
    let reader = Reader::new(conn);
    let mut found: BTreeMap<String, Standing> = BTreeMap::new();
    for line in journal::entries(conn, step)?.into_iter().filter(|line| line.table == Table::Reminder) {
        let Some(after) = line.after else { continue };
        let new = || Standing { id: line.id.clone(), name: String::new(), stands: None, was: line.before.is_some().then(Row::new), now: Row::new() };
        let standing = found.entry(line.id.clone()).or_insert_with(new);
        if let Some(was) = &mut standing.was {
            for (column, value) in line.before.into_iter().flatten() {
                was.entry(column).or_insert(value);
            }
        }
        standing.now.extend(after);
    }
    let mut standing: Vec<Standing> = found.into_values().collect();
    for one in &mut standing {
        one.stands = reader.get(Table::Reminder, &one.id)?;
        if let Some(row) = &one.stands {
            one.name = reader.name_of(Table::Reminder, row)?;
        }
    }
    Ok(standing)
}

/// What a step has set of a reminder, to be written into the workspace.
pub(super) struct Set {
    id: String,
    /// All of the reminder, as the step has it.
    row: Row,
    name: String,
    /// The columns that the step has set; for a new one, all.
    columns: BTreeSet<String>,
}

/// What the step has set of the reminders among `kept`, all that it has changed. How far one has come may only follow from
/// a change of its item, and then waits with that.
pub(super) fn set_by(conn: &Connection, kept: &[Entry]) -> Result<Vec<Set>> {
    let reader = Reader::new(conn);
    let moved = moved(kept);
    let mut set = Vec::new();
    for line in kept.iter().filter(|line| line.table == Table::Reminder) {
        let Some(changed) = &line.before else { continue };
        let row = reader.need(Table::Reminder, &line.id)?;
        let columns = said(&row, changed.keys().cloned().collect(), &moved);
        if !columns.is_empty() {
            set.push(Set { id: line.id.clone(), name: reader.name_of(Table::Reminder, &row)?, row, columns });
        }
    }
    Ok(set)
}

/// The items that are done, open again or due at another time after `lines`.
pub(super) fn moved(lines: &[Entry]) -> BTreeSet<String> {
    let moves = |line: &&Entry| line.table == Table::Task && line.after.iter().flatten().any(|(c, _)| c == "completed_at" || c.starts_with("due_"));
    lines.iter().filter(moves).map(|line| line.id.clone()).collect()
}

/// Those among the `changed` columns of a reminder, now `row`, that were set, and did not only follow from its item.
pub(super) fn said(row: &Row, mut changed: BTreeSet<String>, moved: &BTreeSet<String>) -> BTreeSet<String> {
    let follows = row["task_id"].as_str().is_some_and(|item| moved.contains(item))
        && row["snoozed_until"].is_null()
        && !changed.iter().any(|c| says_when(c));
    changed.retain(|c| !(follows && Table::Reminder.is_course(c)));
    changed
}

/// Writes `set` for `step` into the workspace, from which everything the step had changed has been taken. In `kept`, what
/// comes back when the draft ends without a decision, only what a reminder lacks now remains of it.
pub(super) fn leave(tx: &Connection, step: &str, set: Vec<Set>, kept: &mut Vec<Entry>, now: &Now) -> Result<()> {
    let mut writer = Writer::new(tx, step);
    for one in set {
        one.write(&mut writer, now)?;
        let stands = writer.reader().need(Table::Reminder, &one.id)?;
        let line = leads(&one.id, stands, one.row);
        let at = kept.iter().position(|line| line.table == Table::Reminder && line.id == one.id);
        match (at, line) {
            (Some(at), Some(line)) => kept[at] = line,
            (Some(at), None) => drop(kept.remove(at)),
            (None, _) => {}
        }
    }
    writer.settle()
}

impl Set {
    /// Gives the reminder in the workspace what was set of it, as far as that can stand there.
    fn write(&self, writer: &mut Writer, now: &Now) -> Result<()> {
        let reader = writer.reader();
        let row = match reader.get(Table::Reminder, &self.id)? {
            None if self.columns.contains("id") => self.row.clone(),
            Some(there) if !self.columns.contains("id") => self.onto(there),
            // the person has deleted it
            there => return Err(Error::Refused(vec![changed_since(reader.connection(), Table::Reminder, &self.id, there)?])),
        };
        let row = stand(&reader, row, &self.name, now)?;
        writer.write(Table::Reminder, &self.id, Some(&row))
    }

    /// The reminder as it is `there`, with what was set of it. What belongs together goes together: whoever sets when it
    /// rings sets how far it has come, and says anew what it is about, which the workspace may have had to leave out.
    fn onto(&self, mut there: Row) -> Row {
        let any = |of: &dyn Fn(&str) -> bool| self.columns.iter().any(|c| of(c));
        let (when, course) = (any(&says_when), any(&|c| Table::Reminder.is_course(c)));
        // it may be about something new that the person has made and the draft lacks: nothing is said about it then
        let about = any(&|c| ABOUT.contains(&c)) || when && ABOUT.iter().any(|c| !self.row[*c].is_null());
        let was_alone = ABOUT.iter().all(|c| there[*c].is_null());
        let counts = !self.row["offset_min"].is_null() || !there["offset_min"].is_null();
        let belongs = |c: &str| match c {
            // counted from an item, it is the time of that, which may be another one here
            "next_at" => when || course && !counts,
            _ if Table::Reminder.is_course(c) => when || course,
            _ if ABOUT.contains(&c) => about,
            _ if says_when(c) => when,
            "title" => self.columns.contains(c) || about && was_alone && self.row[c].is_null(),
            _ => self.columns.contains(c),
        };
        there.extend(self.row.iter().filter(|(c, _)| belongs(c)).map(|(c, v)| (c.clone(), v.clone())));
        there
    }
}

/// The line that leads from `there` to `row`, as [`crate::workspace::replay::Replay`] writes it.
fn leads(id: &str, there: Row, mut row: Row) -> Option<Entry> {
    let modified = row.insert(MODIFIED.into(), there[MODIFIED].clone());
    let mut line = Entry::of(Table::Reminder, id, Some(row), Some(there.clone()), false, None)?;
    if let (Some(row), Some(old), Some(modified)) = (&mut line.before, &mut line.after, modified) {
        if row.keys().any(|c| !Table::Reminder.is_course(c)) {
            row.insert(MODIFIED.into(), modified);
            old.insert(MODIFIED.into(), there[MODIFIED].clone());
        }
    }
    Some(line)
}

/// The reminder `row` of a draft, called `name` there, as it can stand in the workspace that `reader` reads.
pub(super) fn stand(reader: &Reader, mut row: Row, name: &str, now: &Now) -> Result<Row> {
    let target = match Table::Reminder.about(&row) {
        Some((table, id)) => reader.get(table, id)?,
        None => None,
    };
    let planned = row["next_at"].as_i64().unwrap_or_default();
    let counts = !row["offset_min"].is_null();
    if counts && (target.is_none() || reminder::first(reader, &row, now)?.is_none_or(|first| first.as_millisecond() != planned)) {
        // for the moment that was meant, whatever the item says here
        let zone = now.zone.iana_name().unwrap_or("UTC");
        let at = Timestamp::from_millisecond(planned).and_then(|at| at.in_tz(zone)).map_err(|_| Error::Invalid { rule: "reminder.date".into() })?;
        let time = at.strftime(if at.second() == 0 { "%H:%M" } else { "%H:%M:%S" }).to_string();
        row.extend([("date", at.date().to_string()), ("time", time), ("zone", zone.to_string())].map(|(c, v)| (c.to_string(), v.into())));
        row.insert("offset_min".into(), Value::Null);
    }
    if target.is_none() {
        ABOUT.iter().for_each(|column| drop(row.insert(column.to_string(), Value::Null)));
        if row["title"].is_null() {
            row.insert("title".into(), name.into());
        }
    }
    let done = target.is_some_and(|target| target.get("completed_at").is_some_and(|at| !at.is_null()));
    if row["state"] == "held" && !done {
        reminder::release(&mut row, now);
    }
    Ok(row)
}

/// The changes a draft makes, `lines`, from what stands in the workspace on: its reminders are there already. `entries`
/// is the journal of the draft's step in its own file, which `reader` reads.
pub(super) fn beyond(reader: &Reader, entries: &[Entry], mut lines: Vec<Entry>, standing: &[Standing]) -> Result<Vec<Entry>> {
    let mut own = Vec::new();
    for one in standing {
        let line = lines.iter().position(|line| line.table == Table::Reminder && line.id == one.id).map(|at| lines.remove(at));
        let Some(stands) = &one.stands else { continue };
        if !is_known(reader, entries, &one.id)? {
            continue;
        }
        let row = reader.get(Table::Reminder, &one.id)?;
        let before = line.and_then(|line| line.after);
        // as the step has left it in the workspace
        let mut there = match &one.was {
            None => Row::new(),
            Some(_) => match row.clone().or_else(|| before.clone()) {
                Some(row) => row,
                None => continue,
            },
        };
        there.extend(before.filter(|_| one.was.is_some()).into_iter().flatten());
        there.extend(one.now.clone());
        own.extend(match row {
            Some(mut row) => {
                by_hand::respect(&mut there, &mut row, stands);
                leads(&one.id, there, row)
            }
            None => Some(Entry { table: Table::Reminder, id: one.id.clone(), before: None, after: Some(there), moved: false, stood: None }),
        });
    }
    // reminders are the last rows to come and the first to go
    let at = lines.iter().position(|line| line.before.is_none()).unwrap_or(lines.len());
    own.sort_by_key(|line| line.before.is_none());
    lines.splice(at..at, own);
    Ok(lines)
}

/// Whether the draft has, or had, the reminder `id` that its step has set in the workspace.
fn is_known(reader: &Reader, entries: &[Entry], id: &str) -> Result<bool> {
    let outside = reader.partial() && scope::is_outside(reader.connection(), Table::Reminder, id)?;
    Ok(!outside && entries.iter().any(|line| line.table == Table::Reminder && line.id == id))
}

/// The reminders in `standing` that the draft has deleted since, except for one that went with what it is about.
pub(super) fn gone(reader: &Reader, step: &str, standing: &[Standing]) -> Result<Vec<Named>> {
    let entries = journal::entries(reader.connection(), step)?;
    let mut gone = Vec::new();
    for one in standing.iter().filter(|one| one.stands.is_some()) {
        let last = entries.iter().rev().find(|line| line.table == Table::Reminder && line.id == one.id);
        let Some(old) = last.filter(|line| line.after.is_none()).and_then(|line| line.before.as_ref()) else { continue };
        if !merged::goes_along(reader, Table::Reminder, old)? {
            gone.push(Named { table: Table::Reminder, id: one.id.clone(), name: one.name.clone() });
        }
    }
    Ok(gone)
}

/// Whether `line`, one of [`beyond`], changes something in a reminder on top of what stands, that a person has to see before
/// the yes. That it is about something now, is called like that and counts from it is what the person has asked for.
pub(super) fn adds(line: &Entry) -> bool {
    let (Some(row), Some(old)) = (&line.before, &line.after) else { return false };
    let says = |row: &Row, column: &str| row.get(column).is_some_and(|value| !value.is_null());
    let moved = if says(row, "offset_min") { says(old, "offset_min") } else { row.contains_key("next_at") };
    row.contains_key("repeat") || says(row, "title") || moved
}

/// Whether a line says something about its row that a person has to hear when it comes or goes with a draft. Of a reminder
/// that was there and is there, nothing was lost: at most it is about something else now.
pub(super) fn tells(line: &Entry) -> bool {
    line.table != Table::Reminder || line.before.is_none() || line.after.is_none()
}

impl Workspace {
    /// Like [`Workspace::edit_directly`], for a change of reminders that must not wait for the yes: with a draft that is
    /// being built for `step`, it lands in the workspace at once and in the draft too. A no leaves it there, and undo
    /// takes it back with the step.
    ///
    /// `f` may add and change reminders and nothing else; to delete one, or to change something else, is
    /// [`DraftFault::Needed`] while there is a draft. It runs a second time when the draft of a part does not hold what
    /// the reminder is about: only the workspace has the change then. One `f` cannot do both, and is refused with
    /// [`DraftFault::Scope`]. It reads the reminders as the person sees them, and all else as the draft has it.
    pub fn edit_at_once<T>(&self, step: &str, mut f: impl FnMut(&mut Edit) -> Result<T>) -> Result<T> {
        let Some(draft) = self.draft()?.filter(|draft| draft.step_id == step) else { return self.edit_directly(step, f) };
        if draft.state != DraftState::Building {
            return Err(DraftFault::State.into());
        }
        let copy = self.open_draft(&draft.id)?.copy;
        let now = self.now();
        // the draft is the outer one: when the workspace refuses, the draft goes back as well
        let both = copy.transact(|inner| {
            step::require_open(inner, step)?;
            self.building(&draft.id, |tx| {
                // what the person has changed is only shown to `f`; of what `f` makes, both files get what it has set
                inner.execute_batch("SAVEPOINT shown")?;
                let waiting = by_hand::show(inner, &Reader::new(tx), step, &of(tx, step)?, &now)?;
                let (out, set) = changed(inner, step, &now, self.new_id.as_ref(), copy.copy, &waiting, &mut f)?;
                inner.execute_batch("ROLLBACK TO shown; RELEASE shown")?;
                for file in [inner, tx] {
                    let mut writer = Writer::new(file, step);
                    set.iter().try_for_each(|one| one.write(&mut writer, &now))?;
                    writer.settle()?;
                }
                Ok(out)
            })
        });
        if !matches!(both, Err(Error::Draft(DraftFault::Scope))) {
            return both;
        }
        copy.transact(|inner| {
            self.building(&draft.id, |tx| {
                let (out, set) = changed(tx, step, &now, self.new_id.as_ref(), None, &BTreeMap::new(), &mut f)?;
                for Set { id, .. } in &set {
                    if Reader::new(inner).get(Table::Reminder, id)?.is_some() && !scope::is_outside(inner, Table::Reminder, id)? {
                        return Err(DraftFault::Scope.into()); // one that the draft knows would differ there from now on
                    }
                    inner.execute("INSERT OR IGNORE INTO outside VALUES ('reminder', ?1)", [id])?;
                }
                Ok(out)
            })
        })
    }

    /// A transaction beside the draft `id`, as long as that is being built.
    fn building<T>(&self, id: &str, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        self.transact(|tx| match record::need(tx, id)?.state {
            DraftState::Building => f(tx),
            DraftState::Previewing => Err(DraftFault::State.into()),
        })
    }
}

/// Runs `f` for `step` and returns, beside its answer, what it has set of each reminder. That is what differs afterwards,
/// and what of a reminder it speaks of was still `waiting` in the draft: it may have been set to the same once more.
fn changed<T>(
    conn: &Connection,
    step: &str,
    now: &Now,
    new_id: &dyn Fn() -> String,
    copy: Option<Copy>,
    waiting: &BTreeMap<String, BTreeSet<String>>,
    f: &mut impl FnMut(&mut Edit) -> Result<T>,
) -> Result<(T, Vec<Set>)> {
    let before = journal::entries(conn, step)?.len();
    let mut edit = Edit::new(conn, step, now.clone(), new_id, copy, true);
    let out = f(&mut edit)?;
    let spoken_of = std::mem::take(&mut edit.reminders);
    edit.finish()?;
    let mut columns: BTreeMap<String, BTreeSet<String>> = waiting.iter().filter(|(id, _)| spoken_of.contains(*id)).map(|(id, columns)| (id.clone(), columns.clone())).collect();
    for line in journal::entries(conn, step)?.split_off(before) {
        let Some(after) = line.after.filter(|_| line.table == Table::Reminder) else { return Err(DraftFault::Needed.into()) };
        columns.entry(line.id).or_default().extend(after.into_iter().map(|(column, _)| column));
    }
    let reader = Reader::new(conn);
    let set = columns.into_iter().map(|(id, columns)| {
        let row = reader.need(Table::Reminder, &id)?;
        Ok(Set { name: reader.name_of(Table::Reminder, &row)?, id, row, columns })
    });
    Ok((out, set.collect::<Result<_>>()?))
}
