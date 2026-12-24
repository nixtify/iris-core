//! What the agent may change in the workspace without a preview: little. More belongs in a draft, which the person looks
//! at first (`DRAFTS.md`).

use super::journal::{self, Entry, MODIFIED};
use super::{Result, Row, Table};
use rusqlite::Connection;
use std::collections::BTreeSet;

/// One step may change this many existing rows directly.
pub(super) const ROWS: usize = 3;

/// How many rows that were there before the step it has changed. New rows do not count, nor do ticks and the manual
/// order. A tag given or taken is a change of the note or the item. Reminders are for a certain time and cannot wait for a
/// preview, so they count only when they are deleted, and not then either when what they were about counts already.
pub(super) fn changed(conn: &Connection, step: &str) -> Result<usize> {
    let (mut added, mut changed) = (BTreeSet::new(), BTreeSet::new());
    let mut reminders = Vec::new();
    for line in journal::entries(conn, step)? {
        let row = owner(&line)?;
        if row.0 == line.table && line.before.is_none() {
            added.insert(row);
        } else if added.contains(&row) {
            continue;
        } else if line.table == Table::Reminder {
            reminders.extend(line.before.filter(|_| line.after.is_none()));
        } else if counts(&line) {
            changed.insert(row);
        }
    }
    let goes_along = |old: &Row| Table::Reminder.about(old).is_some_and(|(table, id)| changed.contains(&(table, id.to_string())));
    Ok(changed.len() + reminders.iter().filter(|old| !goes_along(old)).count())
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
