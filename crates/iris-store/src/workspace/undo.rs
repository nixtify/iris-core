//! Taking a step back: all of it, or nothing with the rows that stand in the way. Only the columns the step changed go
//! back, so what someone else wrote in the same row stays. Undo is a step itself; taking that back is the redo.

use super::journal::{self, Entry};
use super::replay::{self, changed_since, Key, Replay, Times};
use super::{draft, step, Error, Named, Now, Origin, Problem, Reader, Result, Row, State, Step, Table, Workspace};
use rusqlite::Connection;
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
    /// The rows that are as they were, each once. A reminder that only followed its item is not among them. Empty when there was nothing left to do, because all the step did was to
    /// add tags that the person has deleted since.
    pub changes: Vec<Reverted>,
    /// What is not as it was before the step, because the person has deleted these tags since.
    pub lost: Vec<LostTag>,
}

/// A row that an undo has brought back to how it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reverted {
    pub row: Named,
    pub was: Was,
}

/// What the step had done to a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Was {
    Created,
    Deleted,
    Changed,
}

impl Was {
    pub fn code(self) -> &'static str {
        match self {
            Was::Created => "created",
            Was::Deleted => "deleted",
            Was::Changed => "changed",
        }
    }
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
        let now = self.now();
        self.transact(|tx| {
            let step = step::load(tx, id)?;
            if step.origin == Origin::Import {
                return Err(Error::Imported(id.to_string()));
            }
            if step.state == State::Undone {
                return Err(Error::Undone(id.to_string()));
            }
            draft::forbid(tx, id)?;
            let mut entries = journal::entries(tx, id)?;
            require_unchanged(tx, &entries)?;
            let by = step::begin_undo(tx, &step, now.ms)?;
            // first, because it says which changes stand from here on
            step::switch(tx, id)?;
            let (left_out, written) = take_back(tx, &by, &mut entries, &now, step.at)?;
            let tags: Vec<&str> = left_out.iter().filter(|(table, _)| *table == Table::Tag).map(|(_, id)| id.as_str()).collect();
            if !written && !tags.is_empty() {
                // refused, the step can still be taken back once the tag is there again
                return Err(Error::Refused(tags.into_iter().map(|id| changed_since(tx, Table::Tag, id, None)).collect::<Result<_>>()?));
            }
            let lost = left_out.iter().filter_map(|(table, id)| lost_tag(tx, *table, id).transpose()).collect::<Result<_>>()?;
            let changes = reverted(tx, &by)?;
            Ok(TakenBack { step: Step { state: State::Undone, ..step }, by, changes, lost })
        })
    }
}

/// What the undo `by` wrote, seen from the step it took back.
fn reverted(conn: &Connection, by: &str) -> Result<Vec<Reverted>> {
    let lines = journal::entries(conn, by)?;
    let was = |row: &Named| {
        let mut own = lines.iter().filter(|line| (line.table, &line.id) == (row.table, &row.id));
        let first = own.next();
        match (first, own.next_back().or(first)) {
            (_, Some(last)) if last.after.is_none() => Was::Created,
            (Some(first), _) if first.before.is_none() => Was::Deleted,
            // nothing of its own: a tag was put on it or taken off
            _ => Was::Changed,
        }
    };
    let all: Vec<Reverted> = draft::named(conn, lines.iter())?.into_iter().map(|row| Reverted { was: was(&row), row }).collect();
    let mut told = Vec::new();
    for change in &all {
        if change.row.table != Table::Reminder || !only_follows(conn, &lines, &all, change)? {
            told.push(change.clone());
        }
    }
    Ok(told)
}

/// Whether a reminder came or went with what it is about, or rings at another time because of that. Then `all` says
/// enough with the other row.
fn only_follows(conn: &Connection, lines: &[Entry], all: &[Reverted], reminder: &Reverted) -> Result<bool> {
    let own = lines.iter().filter(|line| line.table == Table::Reminder && line.id == reminder.row.id);
    let images: Vec<&Row> = own.flat_map(|line| [&line.before, &line.after]).flatten().collect();
    let now = Reader::new(conn).get(Table::Reminder, &reminder.row.id)?;
    let Some((table, id)) = now.iter().chain(images.iter().copied()).find_map(|row| Table::Reminder.about(row)) else { return Ok(false) };
    let Some(other) = all.iter().find(|other| (other.row.table, other.row.id.as_str()) == (table, id)) else { return Ok(false) };
    Ok(match reminder.was {
        Was::Changed => images.iter().all(|image| image.keys().all(|c| Table::Reminder.is_course(c))),
        was => other.was == was,
    })
}

/// Refuses when something the step changed is no longer as it left it. What went with a deleted tag is nothing to take back.
pub(super) fn require_unchanged(conn: &Connection, entries: &[Entry]) -> Result<()> {
    let problems = replay::changed(conn, entries, |table, id| went_with_a_tag(conn, table, id))?;
    if problems.is_empty() { Ok(()) } else { Err(Error::Refused(problems)) }
}

/// Takes back what `entries` of a step from `since` say, all of it or nothing, and journals that for the step `by`. Returns the tags and links
/// that were left out because the tag is deleted, and whether anything was written.
pub(super) fn take_back(conn: &Connection, by: &str, entries: &mut [Entry], now: &Now, since: i64) -> Result<(BTreeSet<Key>, bool)> {
    oldest_values_first(entries);
    let mut replay = Replay::new(conn, by, Times::OfWhatStands, now, entries, since)?;
    let mut left_out = BTreeSet::new();
    for entry in entries.iter().rev() {
        let row = (entry.table, entry.id.clone());
        if entry.before.is_none() {
            // the step added the row itself, so nothing is missing without it
            left_out.remove(&row);
        } else if only_the_tag_is_gone(&replay.reader(), entry)? || is_deleted_tag(conn, entry.table, &entry.id)? {
            left_out.insert(row);
            continue;
        } else if linked(entry.table, &entry.id)?.is_some_and(|(owner, id, _)| replay.leaves_out(owner, &id)) {
            continue; // whether the tag is there makes no difference any more
        }
        replay.put(entry)?;
    }
    let written = replay.has_written();
    let problems: Vec<Problem> = replay.finish()?.into_iter().filter(|fault| !fault.follows).map(|fault| fault.problem).collect();
    if problems.is_empty() { Ok((left_out, written)) } else { Err(Error::Refused(problems)) }
}

/// Whether a row that is gone is a deleted tag, or went with its tag.
pub(super) fn went_with_a_tag(conn: &Connection, table: Table, id: &str) -> Result<bool> {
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
/// the journal once per change. References keep their turn, because the rows they point at come and go in the step, and so
/// does all of a reminder: when it rings and what it is called depend on what it is about.
fn oldest_values_first(entries: &mut [Entry]) {
    let mut latest: BTreeMap<(Table, String), usize> = BTreeMap::new();
    for i in 0..entries.len() {
        if entries[i].table == Table::Reminder {
            continue;
        }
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
pub(super) fn linked(table: Table, id: &str) -> Result<Option<(Table, String, String)>> {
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
