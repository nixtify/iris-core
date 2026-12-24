//! What the tests share: a workspace on a file with a clock they set, short ways to write rows, and a picture of the
//! whole workspace to compare.

mod columns;
mod crash;
mod draft;
mod file;
mod order;
mod published;
mod random;
mod redo;
mod rules;
mod search;
mod steps;
mod tags;
mod undo;
mod watch;

use super::{link, Edit, Error, LostTag, Origin, Problem, Reason, Result, Row, Slot, State, Table, Workspace};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use tempfile::TempDir;

const START: i64 = 1_800_000_000_000;

/// A workspace in a directory of its own, which goes when the test ends.
struct Fixture {
    ws: Workspace,
    now: Arc<AtomicI64>,
    dir: TempDir,
}

impl std::ops::Deref for Fixture {
    type Target = Workspace;

    fn deref(&self) -> &Workspace {
        &self.ws
    }
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let now = Arc::new(AtomicI64::new(START));
    let ws = open(&dir, &now);
    Fixture { ws, now, dir }
}

fn open(dir: &TempDir, now: &Arc<AtomicI64>) -> Workspace {
    let now = now.clone();
    Workspace::open(dir.path()).unwrap().with_clock(move || now.load(Ordering::Relaxed))
}

impl Fixture {
    fn reopen(self) -> Self {
        let Fixture { ws, now, dir } = self;
        drop(ws);
        Fixture { ws: open(&dir, &now), now, dir }
    }

    /// Like the app starting again after it ended in whatever state.
    fn restart(self) -> Self {
        self.ws.forget_sweep();
        self.reopen()
    }

    fn pass(&self, ms: i64) {
        self.now.fetch_add(ms, Ordering::Relaxed);
    }

    /// A second connection, to look at the file from outside.
    fn raw(&self) -> Connection {
        Connection::open(self.dir.path().join(super::FILE)).unwrap()
    }

    fn try_step<T>(&self, origin: Origin, f: impl FnOnce(&mut Edit) -> Result<T>) -> Result<(String, T)> {
        let step = self.begin_step(origin, None, "")?;
        let out = self.edit(&step, f);
        self.end_step(&step)?;
        Ok((step, out?))
    }

    /// One change as a step of the agent; its id and what `f` returned.
    fn agent<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> (String, T) {
        self.try_step(Origin::Agent, f).unwrap()
    }

    fn user<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> T {
        self.try_step(Origin::User, f).unwrap().1
    }

    fn column(&self, table: Table, id: &str, column: &str) -> Value {
        self.read(|r| r.need(table, id)).unwrap()[column].clone()
    }
}

fn row(value: Value) -> Row {
    match value {
        Value::Object(row) => row,
        other => panic!("not a row: {other}"),
    }
}

/// Short ways to add a row with a readable id.
fn folder(e: &mut Edit, id: &str, parent: Option<&str>) -> Result<String> {
    e.insert(Table::Folder, row(json!({"id": id, "parent_id": parent, "name": id})))
}

fn note(e: &mut Edit, id: &str, folder: Option<&str>) -> Result<String> {
    e.insert(Table::Note, row(json!({"id": id, "folder_id": folder, "title": id, "body": format!("Text von {id}")})))
}

fn list(e: &mut Edit, id: &str) -> Result<String> {
    e.insert(Table::List, row(json!({"id": id, "name": id})))
}

fn section(e: &mut Edit, id: &str, list: &str) -> Result<String> {
    e.insert(Table::Section, row(json!({"id": id, "list_id": list, "name": id})))
}

fn task(e: &mut Edit, id: &str, list: &str, section: Option<&str>, parent: Option<&str>) -> Result<String> {
    e.insert(Table::Task, row(json!({"id": id, "list_id": list, "section_id": section, "parent_id": parent, "title": id})))
}

fn set(e: &mut Edit, table: Table, id: &str, changes: Value) -> Result<()> {
    e.update(table, id, row(changes))
}

/// The rows a change was refused for.
fn refused<T: std::fmt::Debug>(result: Result<T>) -> Vec<Problem> {
    match result {
        Err(Error::Refused(problems)) => problems,
        other => panic!("not refused: {other:?}"),
    }
}

fn problem(table: Table, id: &str, reason: Reason) -> Problem {
    Problem { table, id: id.into(), name: id.into(), reason }
}

/// Every row without its position, and the ids of every group of siblings in order: what a person would see. Two
/// workspaces with other numbers for the same order are equal here.
type Picture = (BTreeMap<(Table, String), Row>, BTreeMap<String, Vec<String>>);

fn picture(ws: &Workspace) -> Picture {
    let mut rows = BTreeMap::new();
    let mut groups: BTreeMap<String, Vec<(i64, String)>> = BTreeMap::new();
    ws.read(|r| {
        for table in Table::ALL {
            let ids = r.rows(&format!("SELECT {} FROM {}", table.shape().key.join(", "), table.name()), [], |r| {
                Ok(if table.shape().key.len() == 1 { r.get(0)? } else { link(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?) })
            })?;
            for id in ids {
                let mut row = r.need(table, &id)?;
                if let Some(columns) = super::order::group(table, &row) {
                    let key: Vec<String> = columns.iter().map(|c| format!("{c}={}", row[*c])).collect();
                    let position = row["position"].as_i64().unwrap();
                    groups.entry(format!("{} {}", table.name(), key.join(" "))).or_default().push((position, id.clone()));
                }
                row.remove("position");
                rows.insert((table, id), row);
            }
        }
        Ok(())
    })
    .unwrap();
    let in_order = |mut ids: Vec<(i64, String)>| {
        ids.sort();
        ids.into_iter().map(|(_, id)| id).collect()
    };
    (rows, groups.into_iter().map(|(k, ids)| (k, in_order(ids))).collect())
}

/// The ids of a table in its manual order, for a table with one group of siblings.
fn ids(ws: &Workspace, table: Table) -> Vec<String> {
    ws.read(|r| r.rows(&format!("SELECT id FROM {} ORDER BY position, id", table.name()), [], |r| r.get(0))).unwrap()
}

fn search(ws: &Workspace, table: Table, term: &str) -> Vec<String> {
    let name = table.name();
    let sql = format!("SELECT {name}.id FROM {name}_fts JOIN {name} ON {name}.doc = {name}_fts.rowid WHERE {name}_fts MATCH ?1 ORDER BY {name}.id");
    ws.read(|r| r.rows(&sql, [format!("\"{term}\"")], |r| r.get(0))).unwrap()
}

/// SQLite's own checks: the file, the references, and the search index against the texts.
fn assert_sound(raw: &Connection) {
    let file: String = raw.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(file, "ok");
    assert!(!raw.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    for index in ["note_fts", "task_fts"] {
        // rank 1 also compares the index with the content table
        raw.execute(&format!("INSERT INTO {index}({index}, rank) VALUES ('integrity-check', 1)"), []).unwrap();
    }
}
