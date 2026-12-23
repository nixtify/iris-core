//! Making the copy. It reads one consistent state through a connection of its own, so that nobody waits for it: a phone
//! may need seconds for a large workspace.

use super::{file, merged, scope, DraftFault, Limits, Scope};
use crate::database::BUSY;
use crate::workspace::{schema, Result, Table, FILE};
use rusqlite::types::ToSqlOutput;
use rusqlite::{params_from_iter, Connection};
use std::path::Path;

pub(super) struct Built {
    /// How many lines the step had in the journal then.
    pub lines: i64,
    pub scope: Option<Scope>,
}

/// Writes the file of the draft `id` for `step`.
pub(super) fn build(home: &Path, id: &str, step: &str, near: Option<&Scope>, limits: Limits) -> Result<Built> {
    std::fs::create_dir_all(super::directory(home))?;
    let mut from = Connection::open(home.join(FILE))?;
    from.busy_timeout(BUSY)?;
    from.pragma_update(None, "temp_store", "memory")?;
    let from = from.transaction()?;
    let scope = if scope::size(&from, None)? <= limits.data {
        None
    } else {
        let scope = near.ok_or(DraftFault::TooLarge)?;
        scope::mark(&from, scope, step)?;
        if scope::size(&from, Some(scope))? > limits.data {
            return Err(DraftFault::TooLarge.into());
        }
        Some(scope.clone())
    };

    let to = Connection::open(file::unfinished(home, id))?;
    if let Some(pages) = limits.pages {
        to.pragma_update(None, "max_page_count", pages)?;
    }
    // nobody reads the file before it is whole, and then it is synced once; the rows come from tables that were checked
    to.pragma_update_and_check(None, "journal_mode", "off", |_| Ok(()))?;
    to.pragma_update(None, "synchronous", "off")?;
    to.pragma_update(None, "foreign_keys", false)?;
    schema::create(&to)?;
    merged::create(&to)?;
    to.execute_batch("BEGIN")?;
    for table in Table::ALL {
        let condition = if scope.is_some() { scope::held(table) } else { "1" };
        copy(&from, &to, table.name(), table.shape().columns, condition, [])?;
    }
    copy(&from, &to, "meta", &["key", "value"], "1", [])?;
    copy(&from, &to, "step", &["id", "origin", "turn_id", "label", "at", "state"], "id = ?1", [step])?;
    let columns = ["step_id", "seq", "table_name", "row_id", "before", "after", "moved", "old_group", "old_prev"];
    let lines = copy(&from, &to, "journal", &columns, "step_id = ?1", [step])?;
    if scope.is_some() {
        scope::note_outside(&from, &to)?;
    }
    to.execute_batch("COMMIT")?;
    to.close().map_err(|(_, error)| error)?;
    file::finish(home, id)?;
    Ok(Built { lines, scope })
}

/// Copies the rows for which `condition` holds and returns how many there were.
pub(super) fn copy<const N: usize>(from: &Connection, to: &Connection, table: &str, columns: &[&str], condition: &str, params: [&str; N]) -> Result<i64> {
    let list = columns.join(", ");
    let marks = vec!["?"; columns.len()].join(", ");
    let mut read = from.prepare(&format!("SELECT {list} FROM {table} WHERE {condition}"))?;
    let mut write = to.prepare(&format!("INSERT INTO {table}({list}) VALUES ({marks})"))?;
    let mut rows = read.query(params_from_iter(params))?;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let values = (0..columns.len()).map(|i| Ok(ToSqlOutput::Borrowed(row.get_ref(i)?))).collect::<Result<Vec<_>>>()?;
        write.execute(params_from_iter(values))?;
        count += 1;
    }
    Ok(count)
}
