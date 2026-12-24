//! What the person has to hear when a draft ended without them: the rebuild is off, and what became of the changes from
//! before it. It is kept in the workspace until somebody says it was shown, because a start of the app may be one that
//! shows nothing.

use crate::workspace::journal::Entry;
use crate::workspace::undo::linked;
use crate::workspace::{Error, Reader, Result, Table, Workspace};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Where the notices are in `meta`.
const KEY: &str = "draft_notices";

/// A row by the name the person knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub table: Table,
    pub id: String,
    pub name: String,
}

/// What became of the changes a step had made before its draft began.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BroughtBack {
    /// These are in the workspace again.
    pub back: Vec<Named>,
    /// These are not, because the person has changed the row since, or something it needs.
    pub missing: Vec<Named>,
}

/// Why a draft ended without a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The app ended while it was being built.
    Interrupted,
    /// Its file is missing or damaged.
    Lost,
    /// An update of the app changed the form of the data.
    Outdated,
}

const WHYS: [(Why, &str); 3] = [(Why::Interrupted, "interrupted"), (Why::Lost, "lost"), (Why::Outdated, "outdated")];

impl Why {
    pub fn code(self) -> &'static str {
        WHYS.iter().find(|(why, _)| *why == self).map(|(_, code)| *code).expect("every reason has a code")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftNotice {
    pub why: Why,
    /// The step the draft belonged to. It is still there if any of its changes came back.
    pub step_id: String,
    pub changes: BroughtBack,
}

impl Workspace {
    /// The drafts that ended without the person, the oldest first. They stay until [`Workspace::forget_draft_notices`].
    pub fn draft_notices(&self) -> Result<Vec<DraftNotice>> {
        load(&self.lock())?.iter().map(from_json).collect()
    }

    /// Drops the first `count` notices, those that were shown.
    pub fn forget_draft_notices(&self, count: usize) -> Result<()> {
        self.transact(|tx| {
            let left = load(tx)?.into_iter().skip(count).collect();
            store(tx, left)
        })
    }
}

pub(super) fn add(conn: &Connection, why: Why, step: &str, changes: &BroughtBack) -> Result<()> {
    let names = |rows: &[Named]| rows.iter().map(|row| json!([row.table.name(), row.id, row.name])).collect::<Vec<_>>();
    let mut notices = load(conn)?;
    notices.push(json!({"why": why.code(), "step": step, "back": names(&changes.back), "missing": names(&changes.missing)}));
    store(conn, notices)
}

fn load(conn: &Connection) -> Result<Vec<Value>> {
    let json: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = ?1", [KEY], |r| r.get(0)).optional()?;
    Ok(json.map(|json| serde_json::from_str(&json)).transpose()?.unwrap_or_default())
}

fn store(conn: &Connection, notices: Vec<Value>) -> Result<()> {
    if notices.is_empty() {
        conn.execute("DELETE FROM meta WHERE key = ?1", [KEY])?;
    } else {
        conn.execute("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)", params![KEY, Value::from(notices).to_string()])?;
    }
    Ok(())
}

fn from_json(notice: &Value) -> Result<DraftNotice> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let names = |rows: &Value| {
        let row = |row: &Value| Some(Named { table: Table::from_name(row[0].as_str()?)?, id: text(&row[1]), name: text(&row[2]) });
        rows.as_array().into_iter().flatten().filter_map(row).collect()
    };
    let why = WHYS.iter().find(|(_, code)| notice["why"] == *code).map(|(why, _)| *why);
    let why = why.ok_or_else(|| Error::Sqlite(rusqlite::types::FromSqlError::InvalidType.into()))?;
    let changes = BroughtBack { back: names(&notice["back"]), missing: names(&notice["missing"]) };
    Ok(DraftNotice { why, step_id: text(&notice["step"]), changes })
}

/// The rows of `lines` by name, each once. A tag put on a note or taken off counts as a change of the note. Of a row that is
/// gone the first line that has its name says it: one about another column does not.
pub(in crate::workspace) fn named<'a>(conn: &Connection, lines: impl Iterator<Item = &'a Entry>) -> Result<Vec<Named>> {
    let mut rows: Vec<Named> = Vec::new();
    for line in lines {
        let (table, id) = match linked(line.table, &line.id)? {
            Some((owner, id, _)) => (owner, id),
            None => (line.table, line.id.clone()),
        };
        let known = rows.iter().position(|row| (row.table, &row.id) == (table, &id));
        if known.is_some_and(|at| !rows[at].name.is_empty()) {
            continue;
        }
        let now = Reader::new(conn).get(table, &id)?;
        let line = [&line.before, &line.after].into_iter().flatten().filter(|_| table == line.table);
        let mut name = String::new();
        for row in now.iter().chain(line) {
            if name.is_empty() {
                name = Reader::new(conn).name_of(table, row)?;
            }
        }
        match known {
            Some(at) => rows[at].name = name,
            None => rows.push(Named { table, id, name }),
        }
    }
    Ok(rows)
}
