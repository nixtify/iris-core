//! Taking a step back: all of it, or nothing with the rows that stand in the way. Only the columns the step changed go
//! back, so what someone else wrote in the same row stays. Undo is a step itself; taking that back is the redo.

use super::journal::{self, Entry, MODIFIED};
use super::order::{self, Back};
use super::table::same;
use super::write::Writer;
use super::{step, Error, Origin, Problem, Reader, Reason, Result, Row, Slot, State, Step, Table, Workspace};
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
    /// What is not as it was before the step, because the person has deleted these tags since.
    pub lost: Vec<LostTag>,
}

/// A note or an item that came back without one of its tags, or a tag that is not as it was because it is gone itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LostTag {
    /// [`Table::Note`] or [`Table::Task`], or [`Table::Tag`] for the tag itself; `name` is then the same as `tag`.
    pub table: Table,
    pub id: String,
    /// The title it has now.
    pub name: String,
    /// The name the tag had.
    pub tag: String,
}

impl Workspace {
    /// Takes the step `id` back. It is refused when a column the step changed has another value by now, when a row it
    /// added is no longer as it left it, or when the result would break a rule, for example because a folder of the
    /// step now holds a new note. Only a deleted tag does not stand in the way: what had it comes back without it (see
    /// [`TakenBack::lost`]), and what got it from the step goes. The tag itself stays deleted; an undo that could do nothing
    /// but pass over it is refused. An import is never taken back: the host has deleted its own copy since.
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
            // first, because it says which changes stand from here on
            step::switch(tx, id)?;
            let mut writer = Writer::new(tx, &by);
            let mut left_out = BTreeSet::new();
            for entry in entries.iter().rev() {
                let row = (entry.table, entry.id.as_str());
                if entry.before.is_none() {
                    // the step added the row itself, so nothing is missing without it
                    left_out.remove(&row);
                } else if only_the_tag_is_gone(&writer.reader(), entry)? || is_deleted_tag(tx, entry.table, &entry.id)? {
                    left_out.insert(row);
                    continue;
                }
                take_back(tx, &mut writer, entry).map_err(|e| name_the_row(&writer, entry, e))?;
            }
            let tags: Vec<&str> = left_out.iter().filter(|(table, _)| *table == Table::Tag).map(|(_, id)| *id).collect();
            if !writer.has_written() && !tags.is_empty() {
                // refused, the step can still be taken back once the tag is there again
                return Err(Error::Refused(tags.into_iter().map(|id| changed_since(tx, Table::Tag, id, None)).collect::<Result<_>>()?));
            }
            writer.settle()?;
            let lost = left_out.into_iter().filter_map(|(table, id)| lost_tag(tx, table, id).transpose()).collect::<Result<_>>()?;
            Ok(TakenBack { step: Step { state: State::Undone, ..step }, by, lost })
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
    let reader = Reader::new(conn);
    let mut problems = Vec::new();
    for ((table, id), left) in rows {
        let now = reader.get(table, id)?;
        if left.there && now.is_none() && went_with_a_tag(conn, table, id)? {
            continue; // nothing of it is left to take back
        }
        if changed.contains(&(table, id)) || !left.fits(now.as_ref()) {
            problems.push(changed_since(conn, table, id, now)?);
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(Error::Refused(problems)) }
}

fn changed_since(conn: &Connection, table: Table, id: &str, now: Option<Row>) -> Result<Problem> {
    let name = match now {
        Some(row) => table.label_of(&row),
        None => journal::last_name(conn, table, id)?.unwrap_or_default(),
    };
    Ok(Problem { table, id: id.to_string(), name, reason: Reason::Changed })
}

/// Whether a row that is gone is a deleted tag, or went with its tag.
fn went_with_a_tag(conn: &Connection, table: Table, id: &str) -> Result<bool> {
    match linked(table, id)? {
        Some((_, _, tag)) => Ok(Reader::new(conn).get(Table::Tag, &tag)?.is_none()),
        None => is_deleted_tag(conn, table, id),
    }
}

/// Whether the row is a tag that someone has deleted, and that deletion stands. A tag that is only missing because the
/// step that added it is undone does not count: it can come back, and what other steps did to it with it.
fn is_deleted_tag(conn: &Connection, table: Table, id: &str) -> Result<bool> {
    Ok(table == Table::Tag && Reader::new(conn).get(table, id)?.is_none() && journal::deleted(conn, table, id)?)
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
            let (stay, go): (Row, Row) = before.into_iter().partition(|(c, _)| stays(c));
            entries[earlier].before = Some(stay);
            entries[i].before.get_or_insert_default().extend(go);
        }
    }
}

/// Whether the way back leads over a link to a tag that no longer exists, while the note or the item is there. The step
/// has not deleted that tag itself, or it would be back by now.
fn only_the_tag_is_gone(reader: &Reader, entry: &Entry) -> Result<bool> {
    let Some((owner, id, tag)) = linked(entry.table, &entry.id)? else { return Ok(false) };
    Ok(reader.get(owner, &id)?.is_some() && reader.get(Table::Tag, &tag)?.is_none())
}

/// What a link connects: the table and the id of the owner, and the id of the tag. `None` for a row that is no link.
fn linked(table: Table, id: &str) -> Result<Option<(Table, String, String)>> {
    let owner = match table {
        Table::NoteTag => Table::Note,
        Table::TaskTag => Table::Task,
        _ => return Ok(None),
    };
    let [id, tag] = <[String; 2]>::try_from(table.key_of(id)?).expect("a link has two keys");
    Ok(Some((owner, id, tag)))
}

/// What the answer says of a tag or a link that was left out; `None` when the note or the item has gone with the undo as
/// well.
fn lost_tag(conn: &Connection, table: Table, id: &str) -> Result<Option<LostTag>> {
    let Some((table, id, tag)) = linked(table, id)? else {
        let name = journal::last_name(conn, table, id)?.unwrap_or_default();
        return Ok(Some(LostTag { table, id: id.to_string(), name: name.clone(), tag: name }));
    };
    let Some(owner) = Reader::new(conn).get(table, &id)? else { return Ok(None) };
    let tag = journal::last_name(conn, Table::Tag, &tag)?.unwrap_or_default();
    Ok(Some(LostTag { table, id, name: table.label_of(&owner), tag }))
}

fn take_back(conn: &Connection, writer: &mut Writer, entry: &Entry) -> Result<()> {
    let Entry { table, id, .. } = entry;
    let Some(before) = &entry.before else { return writer.write(*table, id, None) };
    let reader = writer.reader();
    let current = reader.get(*table, id)?;
    let mut row = current.clone().unwrap_or_default();
    row.extend(before.clone());
    if table.has(MODIFIED) && before.keys().any(|c| c != "position") {
        // not the time from before the step: that change may be gone too by now, or one behind the step may stand
        if let Some(time) = journal::modified(conn, *table, id)? {
            row.insert(MODIFIED.into(), time.into());
        }
    }
    if table.has("position") {
        let stays = current.filter(|current| order::same_group(*table, current, &row));
        let old = entry.stood.as_ref().filter(|stood| order::group_id(*table, &row).as_ref() == Some(&stood.group));
        let position = match (old, stays) {
            (Some(old), _) => match order::place_back(&reader, *table, &row, old.prev.as_deref())? {
                Back::Exactly(position) => position.into(),
                Back::Behind(prev) => writer.make_room(*table, &row, Slot::behind(prev.as_deref()))?.into(),
            },
            // the step did not move it, or someone has put it among other siblings since, where the old place means nothing
            (None, Some(current)) => current["position"].clone(),
            (None, None) => writer.make_room(*table, &row, Slot::Last)?.into(),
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
