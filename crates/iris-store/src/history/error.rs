//! Why the history said no. These texts are for logs; what the person reads comes from the language data.

use crate::database::UnknownVersion;
use crate::text::NameFault;
use rusqlite::ffi;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("history file has version {found}, this build knows {known}")]
    UnknownVersion { found: i64, known: i64 },
    #[error("no {table:?} {id}")]
    NotFound { table: Table, id: String },
    /// A value breaks a rule of the schema. `rule` is the constraint's name there, such as `topic_summary`.
    #[error("refused by {rule}")]
    Invalid { rule: String },
    /// The person gave a title that cannot be one.
    #[error("title: {0}")]
    Title(NameFault),
    /// The conversation was held with another provider, which is not told what this one said.
    #[error("conversation {0} has another receiver")]
    OtherReceiver(String),
    /// The run after the conversation may have read something that is no longer so ([`super::Writer::conclude`]).
    #[error("what the run for conversation {0} has read has changed")]
    Changed(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Sqlite(rusqlite::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table {
    Topic,
    Conversation,
    Message,
}

impl Error {
    /// Another connection kept the file for too long; trying again may work.
    pub fn busy(&self) -> bool {
        matches!(self, Error::Sqlite(e) if matches!(e.sqlite_error_code(), Some(ffi::ErrorCode::DatabaseBusy | ffi::ErrorCode::DatabaseLocked)))
    }

    pub(super) fn not_found(table: Table, id: &str) -> Self {
        Error::NotFound { table, id: id.to_string() }
    }
}

impl From<UnknownVersion> for Error {
    fn from(UnknownVersion { found, known }: UnknownVersion) -> Self {
        Error::UnknownVersion { found, known }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        match &e {
            // "CHECK constraint failed: topic_summary"
            rusqlite::Error::SqliteFailure(code, Some(message)) if code.extended_code == ffi::SQLITE_CONSTRAINT_CHECK => {
                Error::Invalid { rule: message.rsplit(": ").next().unwrap_or(message).to_string() }
            }
            _ => Error::Sqlite(e),
        }
    }
}
