//! What the agent may change in the workspace without a preview: little. More belongs in a draft, which the person looks
//! at first (`DRAFTS.md`).

use super::journal::{self, Entry, MODIFIED};
use super::{Result, Table};
use rusqlite::Connection;
use std::collections::BTreeSet;

/// One step may change this many existing rows directly.
pub(super) const ROWS: usize = 3;

/// How many rows that were there before the step it has changed. New rows do not count, nor do ticks and the manual
/// order. A tag given or taken is a change of the note or the item.
pub(super) fn changed(conn: &Connection, step: &str) -> Result<usize> {
    let (mut added, mut changed) = (BTreeSet::new(), BTreeSet::new());
    for line in journal::entries(conn, step)? {
        let row = owner(&line)?;
        if row.0 == line.table && line.before.is_none() {
            added.insert(row);
        } else if !added.contains(&row) && counts(&line) {
            changed.insert(row);
        }
    }
    Ok(changed.len())
}

/// The row a line is about, for a link to a tag the note or the item.
fn owner(line: &Entry) -> Result<(Table, String)> {
    let table = match line.table {
        Table::NoteTag => Table::Note,
        Table::TaskTag => Table::Task,
        table => return Ok((table, line.id.clone())),
    };
    Ok((table, line.table.key_of(&line.id)?.swap_remove(0)))
}

fn counts(line: &Entry) -> bool {
    // a row as a whole: it was deleted, or it is a link
    let (Some(_), Some(after)) = (&line.before, &line.after) else { return true };
    let only = |columns: &[&str]| after.keys().all(|c| columns.contains(&c.as_str()));
    // only the list: a subtask that went along with its item, which itself has a new position there
    !only(&["list_id", MODIFIED]) && !only(&["position", "completed_at", MODIFIED])
}
