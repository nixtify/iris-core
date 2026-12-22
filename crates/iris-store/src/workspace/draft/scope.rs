//! Drafts of a part. A workspace too large to be copied is rebuilt one folder or one list at a time. Such a draft has all
//! folders, lists, sections, tags and places, so that things can move out of its part, but the notes and items of that
//! part only. The table `outside` in its file says what it does not know in full.

use super::build;
use crate::workspace::journal::Entry;
use crate::workspace::{order, Error, Reader, Result, Table};
use rusqlite::Connection;
use serde_json::{json, Value};

/// A part of the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// A folder and everything below it.
    Folder(String),
    List(String),
}

impl Scope {
    fn parts(&self) -> (Table, &str) {
        match self {
            Scope::Folder(id) => (Table::Folder, id),
            Scope::List(id) => (Table::List, id),
        }
    }

    pub(super) fn to_json(&self) -> String {
        let (table, id) = self.parts();
        json!([table.name(), id]).to_string()
    }

    pub(super) fn from_json(json: &str) -> Result<Self> {
        let [table, id]: [String; 2] = serde_json::from_str(json)?;
        Ok(if table == Table::Folder.name() { Scope::Folder(id) } else { Scope::List(id) })
    }
}

/// Notes on the connection to the workspace, for this connection only, what the draft of `scope` holds: `inside` what it
/// knows in full, `held` which notes and items it gets. The rows of the step itself are always held, because its
/// journal, which goes along, speaks of them.
pub(super) fn mark(from: &Connection, scope: &Scope, step: &str) -> Result<()> {
    let (table, root) = scope.parts();
    Reader::new(from).need(table, root)?;
    from.execute_batch(
        "CREATE TEMP TABLE inside(table_name TEXT, row_id TEXT, PRIMARY KEY (table_name, row_id)) WITHOUT ROWID;
         CREATE TEMP TABLE held(table_name TEXT, row_id TEXT, PRIMARY KEY (table_name, row_id)) WITHOUT ROWID;",
    )?;
    let part: &[&str] = match scope {
        Scope::Folder(_) => &[
            "INSERT INTO inside WITH RECURSIVE below(id) AS (SELECT ?1 UNION SELECT folder.id FROM folder JOIN below ON parent_id = below.id)
                SELECT 'folder', id FROM below",
            "INSERT INTO inside SELECT 'note', note.id FROM note JOIN inside ON table_name = 'folder' AND row_id = folder_id",
        ],
        Scope::List(_) => &[
            "INSERT INTO inside SELECT 'list', ?1",
            "INSERT INTO inside SELECT 'section', id FROM section WHERE list_id = ?1",
            "INSERT INTO inside SELECT 'task', id FROM task WHERE list_id = ?1",
        ],
    };
    for sql in part {
        let mut stmt = from.prepare(sql)?;
        let count = stmt.parameter_count();
        stmt.execute(rusqlite::params_from_iter([root].into_iter().take(count)))?;
    }
    // what the step added has nothing in it that the draft would not know, and nothing lies in a note
    from.execute("INSERT OR IGNORE INTO inside SELECT table_name, row_id FROM journal WHERE step_id = ?1 AND (before IS NULL OR table_name = 'note')", [step])?;
    from.execute("INSERT OR IGNORE INTO inside SELECT 'note', row_id ->> 0 FROM journal WHERE step_id = ?1 AND table_name = 'note_tag'", [step])?;
    from.execute_batch("INSERT INTO held SELECT * FROM inside WHERE table_name IN ('note', 'task')")?;
    from.execute("INSERT OR IGNORE INTO held SELECT 'task', row_id FROM journal WHERE step_id = ?1 AND table_name = 'task'", [step])?;
    from.execute("INSERT OR IGNORE INTO held SELECT 'task', row_id ->> 0 FROM journal WHERE step_id = ?1 AND table_name = 'task_tag'", [step])?;
    // an item cannot be there without the ones it lies in
    from.execute_batch(
        "INSERT OR IGNORE INTO held WITH RECURSIVE up(id) AS (
             SELECT row_id FROM held WHERE table_name = 'task' UNION SELECT parent_id FROM task JOIN up ON task.id = up.id WHERE parent_id IS NOT NULL)
         SELECT 'task', id FROM up",
    )?;
    Ok(())
}

/// The condition for the rows of `table` that a draft of a part gets.
pub(super) fn held(table: Table) -> &'static str {
    match table {
        Table::Note => "id IN (SELECT row_id FROM held WHERE table_name = 'note')",
        Table::NoteTag => "note_id IN (SELECT row_id FROM held WHERE table_name = 'note')",
        Table::Task => "id IN (SELECT row_id FROM held WHERE table_name = 'task')",
        Table::TaskTag => "task_id IN (SELECT row_id FROM held WHERE table_name = 'task')",
        Table::Folder | Table::Tag | Table::List | Table::Section | Table::Place => "1",
    }
}

/// How many bytes the values take that a draft of everything, or of `scope`, copies.
pub(super) fn size(from: &Connection, scope: Option<&Scope>) -> Result<i64> {
    let mut size = 0;
    for table in Table::ALL {
        let bytes: Vec<String> = table.shape().columns.iter().map(|c| format!("coalesce(octet_length({c}), 0)")).collect();
        let condition = if scope.is_some() { held(table) } else { "1" };
        let sql = format!("SELECT coalesce(sum({}), 0) FROM {} WHERE {condition}", bytes.join(" + "), table.name());
        size += from.query_row(&sql, [], |r| r.get::<_, i64>(0))?;
    }
    Ok(size)
}

/// Writes into the draft what it does not know in full. For a tag or a place that is one something outside uses.
pub(super) fn note_outside(from: &Connection, to: &Connection) -> Result<()> {
    from.execute_batch("CREATE TEMP TABLE outside(table_name TEXT, row_id TEXT, PRIMARY KEY (table_name, row_id)) WITHOUT ROWID")?;
    for table in ["folder", "list", "section", "note", "task"] {
        from.execute(
            &format!("INSERT INTO outside SELECT ?1, id FROM {table} WHERE id NOT IN (SELECT row_id FROM inside WHERE table_name = ?1)"),
            [table],
        )?;
    }
    from.execute_batch(
        "INSERT OR IGNORE INTO outside SELECT 'tag', tag_id FROM note_tag WHERE note_id IN (SELECT row_id FROM outside WHERE table_name = 'note');
         INSERT OR IGNORE INTO outside SELECT 'tag', tag_id FROM task_tag WHERE task_id IN (SELECT row_id FROM outside WHERE table_name = 'task');
         INSERT OR IGNORE INTO outside SELECT 'place', place_id FROM task WHERE place_id IS NOT NULL AND id IN (SELECT row_id FROM outside WHERE table_name = 'task');",
    )?;
    to.execute_batch("CREATE TABLE outside(table_name TEXT NOT NULL, row_id TEXT NOT NULL, PRIMARY KEY (table_name, row_id)) STRICT, WITHOUT ROWID")?;
    build::copy(from, to, "outside", &["table_name", "row_id"], "1", [])?;
    Ok(())
}

/// Whether the draft of a part that `conn` is open on does not know the row in full.
pub(in crate::workspace) fn is_outside(conn: &Connection, table: Table, id: &str) -> Result<bool> {
    Ok(conn.prepare_cached("SELECT 1 FROM outside WHERE table_name = ?1 AND row_id = ?2")?.exists([table.name(), id])?)
}

/// What moved to a place outside was put behind everything the draft knows there. Without anything known that would
/// read as "first", but it means "last".
pub(super) fn last_where_nothing_is_known(conn: &Connection, mut lines: Vec<Entry>) -> Result<Vec<Entry>> {
    for line in &mut lines {
        let column = match line.table {
            Table::Note => "folder_id",
            Table::Task => "list_id",
            _ => continue,
        };
        let Some(first) = line.stood.as_ref().filter(|place| place.prev.is_none()) else { continue };
        let row = Reader::new(conn).need(line.table, &line.id)?;
        debug_assert_eq!(order::group_id(line.table, &row).as_ref(), Some(&first.group));
        // among subtasks everything is known: an item outside cannot get any
        if line.table == Table::Task && !row["parent_id"].is_null() {
            continue;
        }
        let into = if line.table == Table::Note { Table::Folder } else { Table::List };
        let known = match &row[column] {
            Value::String(id) => !is_outside(conn, into, id)?,
            _ => false,
        };
        if !known {
            line.stood = None;
        }
    }
    Ok(lines)
}

impl Reader<'_> {
    /// Refuses to show a folder or a list (`None` for the top level of the folders) that a draft of a part does not know
    /// in full: it would look empty. Whoever reads what lies in one with a query of their own asks here first.
    pub fn require_known(&self, table: Table, id: Option<&str>) -> Result<()> {
        let outside = self.partial() && id.map_or(Ok(true), |id| is_outside(self.connection(), table, id))?;
        if outside { Err(Error::Draft(super::DraftFault::Scope)) } else { Ok(()) }
    }
}
