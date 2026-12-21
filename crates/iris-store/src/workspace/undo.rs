//! Taking a step back: all of it, or nothing with the rows that stand in the way.

use super::order::{self, Back};
use super::table::same;
use super::write::{Cause, Writer};
use super::{step, Error, Problem, Reason, Result, Row, Slot, State, Step, Table, Workspace};
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};

/// One line of the journal.
struct Entry {
    table: Table,
    id: String,
    before: Option<Row>,
    after: Option<Row>,
    moved: bool,
    old_prev: Option<String>,
}

impl Workspace {
    /// Takes the step `id` back and returns it, so that the caller can also take back its effects outside the
    /// workspace. It is refused when a row has changed since or when the result would break a rule, for example a
    /// folder of the step that now holds a new note.
    pub fn undo(&self, id: &str) -> Result<Step> {
        self.transact(|tx| {
            let step = step::load(tx, id)?;
            if step.state == State::Undone {
                return Err(Error::Undone(id.to_string()));
            }
            let entries = entries(tx, id)?;
            let mut writer = Writer::new(tx, Cause::Undo);
            require_unchanged(&writer, &entries)?;
            for entry in entries.iter().rev() {
                take_back(&mut writer, entry)?;
            }
            writer.settle()?;
            step::set_state(tx, id, State::Undone)?;
            Ok(Step { state: State::Undone, ..step })
        })
    }
}

fn entries(conn: &Connection, step: &str) -> Result<Vec<Entry>> {
    let mut stmt = conn.prepare_cached(
        "SELECT table_name, row_id, before, after, moved, old_prev FROM journal WHERE step_id = ?1 ORDER BY seq",
    )?;
    let mut rows = stmt.query([step])?;
    let mut entries = Vec::new();
    while let Some(r) = rows.next()? {
        let image = |i| -> Result<Option<Row>> { Ok(r.get::<_, Option<String>>(i)?.map(|json| serde_json::from_str(&json)).transpose()?) };
        let table = Table::from_name(r.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?);
        entries.push(Entry {
            table: table.ok_or(rusqlite::types::FromSqlError::InvalidType).map_err(rusqlite::Error::from)?,
            id: r.get(1)?,
            before: image(2)?,
            after: image(3)?,
            moved: r.get(4)?,
            old_prev: r.get(5)?,
        });
    }
    Ok(entries)
}

/// Whether two states of a row have the same content. Its number in the manual order does not count, because
/// renumbering changes it without anyone having touched the row, and `modified_at` says nothing on its own.
fn same_content(a: &Option<Row>, b: &Option<Row>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.iter().all(|(c, v)| ["position", "modified_at"].contains(&c.as_str()) || b.get(c).is_some_and(|b| same(v, b)))
        }
        _ => false,
    }
}

/// Every row must be what the step left behind, now and each time the step wrote it again. Otherwise someone else
/// changed it in between, and an image from before that change would overwrite it.
fn require_unchanged(writer: &Writer, entries: &[Entry]) -> Result<()> {
    let mut left = BTreeMap::new();
    let mut changed = BTreeSet::new();
    for entry in entries {
        let row = (entry.table, &entry.id);
        if left.insert(row, &entry.after).is_some_and(|after| !same_content(after, &entry.before)) {
            changed.insert(row);
        }
    }
    let mut problems = Vec::new();
    for ((table, id), after) in left {
        let now = writer.reader().get(table, id)?;
        if changed.contains(&(table, id)) || !same_content(&now, after) {
            // a row that is gone still has the name the step gave it
            let name = now.as_ref().or(after.as_ref()).map(|row| table.label_of(row)).unwrap_or_default();
            problems.push(Problem { table, id: id.clone(), name, reason: Reason::Changed });
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(Error::Refused(problems)) }
}

fn take_back(writer: &mut Writer, entry: &Entry) -> Result<()> {
    let Entry { table, id, .. } = entry;
    let Some(before) = &entry.before else { return writer.write(*table, id, None, false) };
    let mut row = before.clone();
    if entry.moved {
        let position = match order::place_back(&writer.reader(), *table, &row, entry.old_prev.as_deref())? {
            Back::Exactly(position) => position,
            Back::Behind(prev) => writer.make_room(*table, &row, Slot::behind(prev.as_deref()))?,
        };
        row.insert("position".into(), position.into());
    } else if let Some(now) = writer.reader().get(*table, id)? {
        // it kept its place, and that may have another number by now
        if let Some(position) = now.get("position") {
            row.insert("position".into(), position.clone());
        }
    }
    writer.write(*table, id, Some(&row), false)
}
