//! Taking a step back: all of it, or nothing with the rows that stand in the way. Only the columns the step changed go
//! back, so what someone else wrote in the same row stays. Undo is a step itself; taking that back is the redo.

use super::journal::{self, Entry, MODIFIED};
use super::order::{self, Back};
use super::table::same;
use super::write::Writer;
use super::{step, Error, Origin, Problem, Reason, Result, Row, Slot, State, Step, Table, Workspace};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// What [`Workspace::undo`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct TakenBack {
    /// The step that was taken back. Its `effects` are for the caller: those of an ordinary step are to be taken back
    /// outside the workspace now. When the step was an undo itself (`undoes`), they are what that undo had taken back
    /// outside. The redo does not repeat them, and the answer to the person says so.
    pub step: Step,
    /// The id of the step that did it. Taking that one back brings the change back.
    pub by: String,
}

impl Workspace {
    /// Takes the step `id` back. It is refused when a column the step changed has another value by now, when a row it
    /// added is no longer as it left it, or when the result would break a rule, for example because a folder of the
    /// step now holds a new note. An import is never taken back: the host has deleted its own copy since.
    pub fn undo(&self, id: &str) -> Result<TakenBack> {
        let now = (self.clock)();
        self.transact(|tx| {
            let step = step::load(tx, id)?;
            if step.origin == Origin::Import {
                return Err(Error::Imported(id.to_string()));
            }
            if step.state == State::Undone {
                return Err(Error::Undone(id.to_string()));
            }
            let mut entries = journal::entries(tx, id)?;
            require_unchanged(tx, &entries)?;
            oldest_values_first(&mut entries);
            let by = step::begin_undo(tx, &step, now)?;
            let mut writer = Writer::new(tx, &by);
            for entry in entries.iter().rev() {
                take_back(&mut writer, entry).map_err(|e| name_the_row(&writer, entry, e))?;
            }
            writer.settle()?;
            step::switch(tx, id)?;
            Ok(TakenBack { step: Step { state: State::Undone, ..step }, by })
        })
    }
}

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

    fn write(&mut self, after: Option<&'a Row>) {
        self.there = after.is_some();
        // renumbering changes `position` without anyone having touched the row, and the time says nothing on its own
        let content = after.into_iter().flatten().filter(|(c, _)| !["position", MODIFIED].contains(&c.as_str()));
        self.columns.extend(content.map(|(c, v)| (c.as_str(), v)));
    }
}

/// What the step changed must be as it left it, now and each time the step wrote it again. Otherwise someone else
/// changed it in between, and the value from before that change would overwrite it.
fn require_unchanged(conn: &Connection, entries: &[Entry]) -> Result<()> {
    let mut rows: BTreeMap<(Table, &str), Left> = BTreeMap::new();
    let mut changed = BTreeSet::new();
    for entry in entries {
        let row = (entry.table, entry.id.as_str());
        if rows.get(&row).is_some_and(|left| !left.fits(entry.before.as_ref())) {
            changed.insert(row);
        }
        rows.entry(row).or_default().write(entry.after.as_ref());
    }
    let reader = super::Reader::new(conn);
    let mut problems = Vec::new();
    for ((table, id), left) in rows {
        let now = reader.get(table, id)?;
        if changed.contains(&(table, id)) || !left.fits(now.as_ref()) {
            let name = match now {
                Some(row) => table.label_of(&row),
                None => journal::last_name(conn, table, id)?.unwrap_or_default(),
            };
            problems.push(Problem { table, id: id.to_string(), name, reason: Reason::Changed });
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(Error::Refused(problems)) }
}

/// Lets a row that the step changed several times go back in one write, the first one on the way back. What the values
/// were in between may not fit what someone else has written since (a time needs a date), and a long text would go into
/// the journal once per change. References keep their turn, because the rows they point at come and go in the step.
fn oldest_values_first(entries: &mut [Entry]) {
    let mut latest: BTreeMap<(Table, String), usize> = BTreeMap::new();
    for i in 0..entries.len() {
        let row = (entries[i].table, entries[i].id.clone());
        if entries[i].before.is_none() || entries[i].after.is_none() {
            latest.remove(&row);
        } else if let Some(earlier) = latest.insert(row, i) {
            let references = entries[i].table.shape().references;
            let stays = |c: &str| c == "position" || references.iter().any(|(r, _)| *r == c);
            let before = entries[earlier].before.take().unwrap_or_default();
            let (stay, mut go): (Row, Row) = before.into_iter().partition(|(c, _)| stays(c));
            entries[earlier].before = Some(stay);
            let left = entries[earlier].after.as_ref().and_then(|row| row.get(MODIFIED)).cloned();
            let (before, after) = (entries[i].before.get_or_insert_default(), entries[i].after.get_or_insert_default());
            match (before.get(MODIFIED), left) {
                // someone else has changed the row in between, and that change stays
                (Some(found), Some(left)) if *found != left => drop(go.remove(MODIFIED)),
                (None, Some(left)) => drop(after.insert(MODIFIED.into(), left)),
                _ => {}
            }
            before.extend(go);
        }
    }
}

fn take_back(writer: &mut Writer, entry: &Entry) -> Result<()> {
    let Entry { table, id, .. } = entry;
    let Some(before) = &entry.before else { return writer.write(*table, id, None) };
    let reader = writer.reader();
    let current = reader.get(*table, id)?;
    let mut row = current.clone().unwrap_or_default();
    row.extend(before.clone());
    if let (Some(current), Some(after)) = (&current, &entry.after) {
        // the time of the newest change that is still in the row: the old one, unless someone has written since
        if after.contains_key(MODIFIED) && current[MODIFIED] != after[MODIFIED] {
            row.insert(MODIFIED.into(), current[MODIFIED].clone());
        }
    }
    if let Some(stood) = &entry.stood {
        let position = if order::group_id(*table, &row).as_ref() == Some(&stood.group) {
            match order::place_back(&reader, *table, &row, stood.prev.as_deref())? {
                Back::Exactly(position) => position.into(),
                Back::Behind(prev) => writer.make_room(*table, &row, Slot::behind(prev.as_deref()))?.into(),
            }
        } else {
            // someone has put it among other siblings since, where the old place means nothing
            match current.filter(|current| order::same_group(*table, current, &row)) {
                Some(current) => current["position"].clone(),
                None => writer.make_room(*table, &row, Slot::Last)?.into(),
            }
        };
        row.insert("position".into(), position);
    }
    writer.write(*table, id, Some(&row))
}

/// A rule of the schema that the old values break together with newer ones, told like every other refusal.
fn name_the_row(writer: &Writer, entry: &Entry, error: Error) -> Error {
    let Error::Invalid { rule } = error else { return error };
    match writer.reader().problem(entry.table, &entry.id, Reason::Breaks { rule }) {
        Ok(problem) => Error::Refused(vec![problem]),
        Err(error) => error,
    }
}
