//! Why a change was refused. These texts are for logs; what the person reads comes from the language data.

use super::{DraftFault, Table};
use crate::database::UnknownVersion;
use rusqlite::{ffi, ErrorCode};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("workspace file has version {found}, this build knows {known}")]
    UnknownVersion { found: i64, known: i64 },
    /// A value breaks a rule of the schema. `rule` is the constraint's name there (`task_priority`), or the column.
    #[error("refused by {rule}")]
    Invalid { rule: String },
    /// The change does not fit the other rows. Nothing of it was kept.
    #[error("refused: {0:?}")]
    Refused(Vec<Problem>),
    #[error("no {} {id}", table.name())]
    NoRow { table: Table, id: String },
    #[error("{} {id} exists", table.name())]
    Exists { table: Table, id: String },
    /// A column that does not exist or that only the store itself writes.
    #[error("{}.{column} cannot be set", table.name())]
    Column { table: Table, column: String },
    #[error("no step {0}")]
    NoStep(String),
    /// The step has ended or was undone.
    #[error("step {0} is closed")]
    StepClosed(String),
    #[error("step {0} is undone already")]
    Undone(String),
    /// What an import brought cannot be taken back: the host has deleted its own copy since.
    #[error("step {0} is an import")]
    Imported(String),
    #[error("draft: {0:?}")]
    Draft(DraftFault),
    /// Another connection has kept the file locked for longer than a write waits. Nothing was changed, and trying again
    /// may work.
    #[error("the workspace is busy")]
    Busy,
    #[error("a read tried to write: {0}")]
    NotARead(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Sqlite(rusqlite::Error),
}

/// One row that stands in the way, with the name the person knows it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub table: Table,
    pub id: String,
    /// Title or name; empty for a tag link.
    pub name: String,
    pub reason: Reason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// Undo: what the step changed in the row is no longer as the step left it. Draft: what it changed is no longer as
    /// the draft found it.
    Changed,
    /// Undo and draft: their values and what was written since break this rule of the schema together (see [`Error::Invalid`]).
    Breaks { rule: String },
    /// The row `column` points at does not exist.
    Missing { column: &'static str },
    /// The row cannot go, because row `id` of `table` still points at it.
    UsedBy { table: Table, id: String },
    /// A sibling has the same name, upper and lower case aside.
    NameTaken,
    /// The row would lie inside itself.
    Cycle,
    /// The row that `column` points at belongs to another list.
    OtherList { column: &'static str },
    /// A reminder hangs on the time its item is due, and that has none.
    NoDueTime,
}

impl Reason {
    /// A name for it that does not change, for the host and the model.
    pub fn code(&self) -> &'static str {
        match self {
            Reason::Changed => "changed",
            Reason::Breaks { .. } => "breaks_rule",
            Reason::Missing { .. } => "missing",
            Reason::UsedBy { .. } => "used_by",
            Reason::NameTaken => "name_taken",
            Reason::Cycle => "cycle",
            Reason::OtherList { .. } => "other_list",
            Reason::NoDueTime => "no_due_time",
        }
    }
}

impl From<UnknownVersion> for Error {
    fn from(UnknownVersion { found, known }: UnknownVersion) -> Self {
        Error::UnknownVersion { found, known }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        const RULES: [i32; 3] = [ffi::SQLITE_CONSTRAINT_CHECK, ffi::SQLITE_CONSTRAINT_NOTNULL, ffi::SQLITE_CONSTRAINT_DATATYPE];
        match &e {
            // "CHECK constraint failed: task_priority", "NOT NULL constraint failed: task.title"
            rusqlite::Error::SqliteFailure(code, Some(message)) if RULES.contains(&code.extended_code) => {
                Error::Invalid { rule: message.rsplit(": ").next().unwrap_or(message).to_string() }
            }
            rusqlite::Error::SqliteFailure(code, _) if matches!(code.code, ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Error::Busy,
            _ => Error::Sqlite(e),
        }
    }
}
