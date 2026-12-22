//! The workspace: folders, notes, task lists and their undo in one SQLite file that only the core opens
//! (`docs/adr/0009`).
//!
//! Every change belongs to a step and goes through [`Edit`], which journals it in the same transaction; that is what
//! [`Workspace::undo`] works from. Code that builds on this (notes, lists) lives outside this module on purpose: it
//! gets an [`Edit`] or a [`Reader`], never the connection, so it cannot write past the journal.

mod check;
mod edit;
mod error;
mod journal;
mod order;
mod read;
mod schema;
mod step;
mod table;
mod undo;
mod write;

pub use edit::Edit;
pub use error::{Error, Problem, Reason, Result};
pub use order::Slot;
pub use read::Reader;
pub use step::{Origin, State, Step};
pub use table::{link, Row, Table};
pub use undo::{LostTag, TakenBack};

use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// The workspace's file inside the directory the host passes.
const FILE: &str = "workspace.db";

type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

/// One open workspace. Several may be open on the same file, for example one in a broadcast receiver: writes take
/// turns, and a read sees the state of one moment.
pub struct Workspace {
    conn: Mutex<Connection>,
    /// Now, in epoch milliseconds.
    clock: Clock,
}

impl Workspace {
    /// Opens the workspace in `dir` and creates what is missing. A file of a newer version is refused, unchanged.
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        Self::with(Connection::open(dir.join(FILE))?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::with(Connection::open_in_memory()?)
    }

    fn with(mut conn: Connection) -> Result<Self> {
        schema::prepare(&mut conn)?;
        Ok(Self { conn: Mutex::new(conn), clock: Box::new(system_time) })
    }

    /// Takes the time from `clock` (epoch milliseconds) instead of the system.
    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    /// Runs `f` on one consistent state. `f` must not call the workspace itself.
    pub fn read<T>(&self, f: impl FnOnce(&Reader) -> Result<T>) -> Result<T> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        f(&Reader::new(&tx))
    }

    /// Runs `f` as one change of the open step `step`: all of it lands, or nothing when `f` or a check fails.
    /// `f` must not call the workspace itself.
    pub fn edit<T>(&self, step: &str, f: impl FnOnce(&mut Edit) -> Result<T>) -> Result<T> {
        let now = (self.clock)();
        self.transact(|tx| {
            step::require_open(tx, step)?;
            let mut edit = Edit::new(tx, step, now);
            let out = f(&mut edit)?;
            edit.finish()?;
            Ok(out)
        })
    }

    /// One write transaction. It takes the write lock at once, so what `f` reads cannot change before it writes; an
    /// error or a panic in `f` rolls back.
    fn transact<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// A panic inside a transaction has rolled it back while unwinding, so the connection is still good.
    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn system_time() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests;
