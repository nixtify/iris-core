//! Bringing rows to what lines of the journal say was `before`, for undo and for the end of a draft alike. All rules
//! about what may stand in the way are here and in [`super::check`]: what changed since, what is missing, what still
//! points at a row, and which rules old and new values break together.

use super::journal::{self, Entry, MODIFIED};
use super::order::{self, Back};
use super::table::same;
use super::write::Writer;
use super::{reminder, Error, Now, Problem, Reader, Reason, Result, Row, Slot, Table};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A row by its table and id.
pub(super) type Key = (Table, String);

/// What a step left of a row, as far as its journal tells: every column of a row it added, otherwise those it changed.
#[derive(Default)]
struct Left<'a> {
    there: bool,
    columns: BTreeMap<&'a str, &'a Value>,
}

impl<'a> Left<'a> {
    /// Whether `row` (or the part of it that a journal line shows) still is what the step left.
    fn fits(&self, row: Option<&Row>) -> bool {
        match row {
            Some(row) => self.there && self.columns.iter().all(|(c, left)| row.get(*c).is_none_or(|v| same(v, left))),
            None => !self.there,
        }
    }

    fn write(&mut self, table: Table, after: Option<&'a Row>) {
        self.there = after.is_some();
        // renumbering changes `position` without anyone having touched the row, a reminder goes on by itself, and the
        // time says nothing on its own
        let content = after.into_iter().flatten().filter(|(c, _)| !["position", MODIFIED].contains(&c.as_str()) && !table.is_course(c));
        self.columns.extend(content.map(|(c, v)| (c.as_str(), v)));
    }
}

/// The rows that are not as the lines left them, now and each time the lines wrote them again. Someone else changed
/// those in between, and the value from before that change would overwrite it. A row that is missing is no problem when
/// `excused` says so.
pub(super) fn changed(conn: &Connection, lines: &[Entry], excused: impl Fn(Table, &str) -> Result<bool>) -> Result<Vec<Problem>> {
    let mut rows: BTreeMap<(Table, &str), Left> = BTreeMap::new();
    let mut between = BTreeSet::new();
    for line in lines {
        let row = (line.table, line.id.as_str());
        if rows.get(&row).is_some_and(|left| !left.fits(line.before.as_ref())) {
            between.insert(row);
        }
        rows.entry(row).or_default().write(line.table, line.after.as_ref());
    }
    let reader = Reader::new(conn);
    let mut problems = Vec::new();
    for ((table, id), left) in rows {
        let now = reader.get(table, id)?;
        // of a reminder that only went on, nothing is missing either
        if left.there && now.is_none() && (left.columns.is_empty() && table == Table::Reminder || excused(table, id)?) {
            continue;
        }
        if between.contains(&(table, id)) || !left.fits(now.as_ref()) {
            problems.push(changed_since(conn, table, id, now)?);
        }
    }
    Ok(problems)
}

pub(super) fn changed_since(conn: &Connection, table: Table, id: &str, now: Option<Row>) -> Result<Problem> {
    let name = match now {
        Some(row) => Reader::new(conn).name_of(table, &row)?,
        None => journal::last_name(conn, table, id)?.unwrap_or_default(),
    };
    Ok(Problem { table, id: id.to_string(), name, reason: Reason::Changed })
}

/// The reminders that have come further since `lines`: they rang, or the person put them off or is done with them. How
/// far they are now stays, whatever the lines say about it. One that the lines deleted may have been back meanwhile and
/// gone again; it had come as far as it was then.
fn gone_on(conn: &Connection, lines: &[Entry]) -> Result<BTreeSet<String>> {
    // how far each was, and whether it was there
    let mut left: BTreeMap<&str, (&Row, bool)> = BTreeMap::new();
    for line in lines.iter().filter(|line| line.table == Table::Reminder) {
        match (&line.before, &line.after) {
            (_, Some(after)) if after.keys().any(|c| line.table.is_course(c)) => left.insert(&line.id, (after, true)),
            (Some(before), None) => left.insert(&line.id, (before, false)),
            _ => continue,
        };
    }
    let reader = Reader::new(conn);
    let mut found = BTreeSet::new();
    for (id, (was, was_there)) in left {
        let now = reader.get(Table::Reminder, id)?;
        if now.is_some() != was_there {
            continue;
        }
        let Some(now) = now.map_or_else(|| journal::last_row(conn, Table::Reminder, id), |now| Ok(Some(now)))? else { continue };
        if was.iter().any(|(c, v)| Table::Reminder.is_course(c) && !same(v, &now[c])) {
            found.insert(id.to_string());
        }
    }
    Ok(found)
}

/// Which time a row has afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Times {
    /// That of its newest change that stands, from the journal. For undo, which takes a change away.
    OfWhatStands,
    /// The one in the line, unless the row has changed since. For changes that land now but were made before.
    OfTheLine,
}

/// Something that stands in the way of a line, or of the result.
pub(super) struct Fault {
    pub problem: Problem,
    /// It is there only because another row could not be written.
    pub follows: bool,
}

/// One pass over lines. A row that cannot be written is left out and noted, so that one pass finds everything that
/// stands in the way; whoever does not want the rest without it rolls back.
pub(super) struct Replay<'a> {
    conn: &'a Connection,
    writer: Writer<'a>,
    times: Times,
    left_out: BTreeSet<Key>,
    faults: Vec<Fault>,
    now: Now,
    /// When the lines were made.
    since: i64,
    /// The reminders that a line has given back how far they had come.
    settled: BTreeSet<String>,
    /// See [`gone_on`].
    gone_on: BTreeSet<String>,
    /// Those among them that a line moved to another time.
    moved: BTreeSet<String>,
}

impl<'a> Replay<'a> {
    /// `step` gets what this writes into its journal. `lines` are those that [`Replay::put`] gets, in the order of the
    /// journal, and `since` is when they were made.
    pub fn new(conn: &'a Connection, step: &'a str, times: Times, now: &Now, lines: &[Entry], since: i64) -> Result<Self> {
        Ok(Self {
            conn,
            writer: Writer::new(conn, step),
            times,
            left_out: BTreeSet::new(),
            faults: Vec::new(),
            now: now.clone(),
            since,
            settled: BTreeSet::new(),
            gone_on: gone_on(conn, lines)?,
            moved: BTreeSet::new(),
        })
    }

    pub fn reader(&self) -> Reader<'a> {
        self.writer.reader()
    }

    pub fn has_written(&self) -> bool {
        self.writer.has_written()
    }

    /// Leaves a row out from the start. What then fails because of it only follows.
    pub fn leave_out(&mut self, table: Table, id: &str) {
        self.left_out.insert((table, id.to_string()));
    }

    pub fn leaves_out(&self, table: Table, id: &str) -> bool {
        self.left_out.contains(&(table, id.to_string()))
    }

    /// Brings the row of `line` to its `before`.
    pub fn put(&mut self, line: &Entry) -> Result<()> {
        let row = (line.table, line.id.clone());
        if self.left_out.contains(&row) {
            return Ok(());
        }
        let problems = match self.write(line) {
            Ok(()) => return Ok(()),
            Err(Error::Refused(problems)) => problems,
            // a rule of the schema that the old values break together with newer ones, told like every other refusal
            Err(Error::Invalid { rule }) => vec![self.reader().problem(line.table, &line.id, Reason::Breaks { rule })?],
            Err(error) => return Err(error),
        };
        for problem in problems {
            let because_of = match &problem.reason {
                Reason::Missing { column } => target(line.table, column, line.before.as_ref()),
                Reason::UsedBy { table, id } => Some((*table, id.clone())),
                _ => None,
            };
            let follows = because_of.is_some_and(|row| self.left_out.contains(&row));
            self.faults.push(Fault { problem, follows });
        }
        self.left_out.insert(row);
        Ok(())
    }

    /// Brings the reminders in line with the rows that were written, checks these against the rest, and returns
    /// everything that stands in the way.
    pub fn finish(mut self) -> Result<Vec<Fault>> {
        let way = reminder::Way::Back { settled: &self.settled, gone_on: &self.gone_on, since: self.since };
        reminder::follow(&mut self.writer, &self.now, &way)?;
        for (ids, anew) in [(&self.settled, false), (&self.moved, true)] {
            for id in ids {
                reminder::catch_up(&mut self.writer, id, &self.now, self.since, anew)?;
            }
        }
        let rules = self.writer.problems()?;
        self.faults.extend(rules.into_iter().map(|problem| Fault { problem, follows: false }));
        Ok(self.faults)
    }

    fn write(&mut self, line: &Entry) -> Result<()> {
        let Entry { table, id, .. } = line;
        let Some(before) = &line.before else { return self.writer.write(*table, id, None) };
        let reader = self.reader();
        let current = reader.get(*table, id)?;
        if current.is_none() && before.keys().all(|c| table.is_course(c)) {
            return Ok(()); // the reminder is gone, and how far it had come with it
        }
        let mut row = current.clone().unwrap_or_default();
        row.extend(before.clone());
        let further = match &current {
            _ if *table != Table::Reminder || !self.gone_on.contains(id) => None,
            Some(current) => Some(current.clone()),
            None => journal::last_row(self.conn, *table, id)?,
        };
        if let Some(further) = further {
            row.extend(further.iter().filter(|(c, _)| table.is_course(c)).map(|(c, v)| (c.clone(), v.clone())));
            if reminder::is_moved(&reader, &further, &row, &self.now)? {
                self.moved.insert(id.clone());
            } else if before.keys().any(|c| reminder::says_when(c)) {
                self.settled.insert(id.clone());
            }
        } else if *table == Table::Reminder && before.keys().any(|c| table.is_course(c) || reminder::says_when(c)) {
            self.settled.insert(id.clone());
        }
        if let Some(time) = self.modified(line, before, current.as_ref())? {
            row.insert(MODIFIED.into(), time.into());
        }
        if table.has("position") {
            let stays = current.filter(|current| order::same_group(*table, current, &row));
            let old = line.stood.as_ref().filter(|stood| order::group_id(*table, &row).as_ref() == Some(&stood.group));
            let position = match (old, stays) {
                (Some(old), _) => match order::place_back(&reader, *table, &row, old.prev.as_deref())? {
                    Back::Exactly(position) => position.into(),
                    Back::Behind(prev) => self.writer.make_room(*table, &row, Slot::behind(prev.as_deref()))?.into(),
                },
                // the step did not move it, or someone has put it among other siblings since, where the old place means nothing
                (None, Some(current)) => current["position"].clone(),
                (None, None) => self.writer.make_room(*table, &row, Slot::Last)?.into(),
            };
            row.insert("position".into(), position);
        }
        self.writer.write(*table, id, Some(&row))
    }

    /// The time the row gets, `None` to keep what is in `before` or in the row.
    fn modified(&self, line: &Entry, before: &Row, current: Option<&Row>) -> Result<Option<i64>> {
        if !line.table.has(MODIFIED) || !before.keys().any(|c| c != "position" && !line.table.is_course(c)) {
            return Ok(None);
        }
        match self.times {
            // not the time from before the step: that change may be gone too by now, or one behind the step may stand
            Times::OfWhatStands => journal::modified(self.conn, line.table, &line.id),
            Times::OfTheLine => {
                let time = |row: Option<&Row>| row.and_then(|row| row.get(MODIFIED)).and_then(Value::as_i64);
                Ok(time(current).max(time(Some(before))))
            }
        }
    }
}

/// The row that `column` of a row points at.
pub(super) fn target(table: Table, column: &str, row: Option<&Row>) -> Option<Key> {
    let (_, to) = table.shape().references.iter().find(|(c, _)| *c == column)?;
    Some((*to, row?.get(column)?.as_str()?.to_string()))
}
