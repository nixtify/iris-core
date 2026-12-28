//! The journal: one line per row that a step wrote. Undo works from it alone.

use super::table::same;
use super::{Reader, Result, Row, Table};
use rusqlite::{params, Connection, OptionalExtension};

/// The column that says when the content of a row last changed. The journal keeps it beside what changed, but it never
/// counts as a change.
pub(super) const MODIFIED: &str = "modified_at";

/// One line of the journal.
pub(super) struct Entry {
    pub table: Table,
    pub id: String,
    /// The row before and after the write, `None` where there was none. A row that came or went is here as a whole,
    /// otherwise only the columns that changed, so that moving a long note does not cost its text twice.
    pub before: Option<Row>,
    pub after: Option<Row>,
    /// The write gave the row another place in the manual order. Without it a new `position` is only a new number for
    /// the old place.
    pub moved: bool,
    /// The place it had until then.
    pub stood: Option<Place>,
}

/// A place in the manual order that outlives new numbers.
#[derive(Clone)]
pub(super) struct Place {
    /// The siblings it is among (see [`super::order::group_id`]).
    pub group: String,
    /// The sibling right before it, `None` for the first place.
    pub prev: Option<String>,
}

impl Entry {
    /// The line for a write that turned the whole row `before` into `after`; `None` when nothing changed.
    pub fn of(table: Table, id: &str, before: Option<Row>, after: Option<Row>, moved: bool, stood: Option<Place>) -> Option<Self> {
        let (before, after) = match (before, after) {
            (Some(mut before), Some(mut after)) => {
                let differs = |c: &str| !same(&before[c], &after[c]);
                // how far a reminder has come is one thing in several columns, and whoever undoes needs to see it whole
                let went_on = before.keys().any(|c| table.is_course(c) && differs(c));
                let changed = |c: &str| moved && c == "position" || differs(c) || went_on && table.is_course(c);
                let columns: Vec<String> = before.keys().filter(|c| changed(c)).cloned().collect();
                if columns.is_empty() {
                    return None;
                }
                before.retain(|c, _| columns.contains(c));
                after.retain(|c, _| columns.contains(c));
                (Some(before), Some(after))
            }
            whole => whole,
        };
        Some(Self { table, id: id.to_string(), before, after, moved, stood })
    }

    /// Whether the line only says that siblings got new numbers.
    fn renumbers(&self) -> bool {
        !self.moved && self.before.is_some() && self.after.as_ref().is_some_and(|row| row.keys().all(|c| c == "position"))
    }
}

pub(super) fn record(conn: &Connection, step: &str, entry: &Entry) -> Result<()> {
    let json = |row: &Option<Row>| row.as_ref().map(serde_json::to_string).transpose();
    let (group, prev) = entry.stood.as_ref().map_or((None, None), |place| (Some(&place.group), place.prev.as_ref()));
    conn.prepare_cached(
        "INSERT INTO journal(step_id, seq, table_name, row_id, before, after, moved, old_group, old_prev)
         VALUES (?1, (SELECT coalesce(max(seq), 0) + 1 FROM journal WHERE step_id = ?1), ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?
    .execute(params![step, entry.table.name(), entry.id, json(&entry.before)?, json(&entry.after)?, entry.moved, group, prev])?;
    Ok(())
}

/// What the step did, in its order. Lines that only renumber are left out: nobody changed those rows.
pub(super) fn entries(conn: &Connection, step: &str) -> Result<Vec<Entry>> {
    let mut stmt = conn.prepare_cached(
        "SELECT table_name, row_id, before, after, moved, old_group, old_prev FROM journal WHERE step_id = ?1 ORDER BY seq",
    )?;
    let mut rows = stmt.query([step])?;
    let mut entries = Vec::new();
    while let Some(r) = rows.next()? {
        let image = |i| -> Result<Option<Row>> { Ok(r.get::<_, Option<String>>(i)?.map(|json| serde_json::from_str(&json)).transpose()?) };
        let table = Table::from_name(r.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?);
        let prev = r.get(6)?;
        let entry = Entry {
            table: table.ok_or(rusqlite::types::FromSqlError::InvalidType).map_err(rusqlite::Error::from)?,
            id: r.get(1)?,
            before: image(2)?,
            after: image(3)?,
            moved: r.get(4)?,
            stood: r.get::<_, Option<String>>(5)?.map(|group| Place { group, prev }),
        };
        if !entry.renumbers() {
            entries.push(entry);
        }
    }
    Ok(entries)
}

/// The time of the newest change of a row that stands: written by a step that is not undone. When steps so old that the
/// journal has dropped them made all of those, it is the time the row had before the oldest change still known.
pub(super) fn modified(conn: &Connection, table: Table, id: &str) -> Result<Option<i64>> {
    // an undo writes no change of its own, it only decides which ones stand; what a draft withdrew is no change at all
    let written = "FROM journal JOIN step ON step.id = step_id WHERE table_name = ?1 AND row_id = ?2 AND undoes IS NULL
        AND step_id NOT IN (SELECT id FROM draft)";
    let sql = format!(
        "SELECT coalesce(
             (SELECT after ->> 'modified_at' {written} AND state <> 'undone' AND after ->> 'modified_at' IS NOT NULL
              ORDER BY journal.rowid DESC LIMIT 1),
             (SELECT before ->> 'modified_at' {written} AND before ->> 'modified_at' IS NOT NULL
              ORDER BY journal.rowid LIMIT 1))"
    );
    Ok(conn.prepare_cached(&sql)?.query_row([table.name(), id], |r| r.get(0))?)
}

/// Whether the newest change of a row that stands is its deletion. As in [`modified`], an undo is no change of its own.
pub(super) fn deleted(conn: &Connection, table: Table, id: &str) -> Result<bool> {
    let newest = conn
        .prepare_cached(
            "SELECT after IS NULL FROM journal JOIN step ON step.id = step_id
             WHERE table_name = ?1 AND row_id = ?2 AND undoes IS NULL AND state <> 'undone' ORDER BY journal.rowid DESC LIMIT 1",
        )?
        .query_row([table.name(), id], |r| r.get(0))
        .optional()?;
    Ok(newest.unwrap_or(false))
}

/// A row that is gone as it was when it was deleted for the last time.
pub(super) fn last_row(conn: &Connection, table: Table, id: &str) -> Result<Option<Row>> {
    let deleted: Option<String> = conn
        .prepare_cached(
            "SELECT before FROM journal WHERE table_name = ?1 AND row_id = ?2 AND before IS NOT NULL AND after IS NULL
             ORDER BY rowid DESC LIMIT 1",
        )?
        .query_row([table.name(), id], |r| r.get(0))
        .optional()?;
    Ok(deleted.map(|json| serde_json::from_str(&json)).transpose()?)
}

/// The name of a row that is gone.
pub(super) fn last_name(conn: &Connection, table: Table, id: &str) -> Result<Option<String>> {
    last_row(conn, table, id)?.map(|row| Reader::new(conn).name_of(table, &row)).transpose()
}
