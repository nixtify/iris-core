//! The workspace: folders, notes, task lists and their undo in one SQLite file that only the core opens
//! (`docs/adr/0009`).
//!
//! Every change belongs to a step and goes through [`Edit`], which journals it in the same transaction; that is what
//! [`Workspace::undo`] works from. Code that builds on this (notes, lists) lives outside this module on purpose: it
//! gets an [`Edit`] or a [`Reader`], never the connection, so it cannot write past the journal.

mod check;
mod direct;
mod draft;
mod edit;
mod error;
mod journal;
mod order;
mod read;
mod reminder;
mod replay;
mod schema;
mod step;
mod table;
mod undo;
mod watch;
mod write;

pub use draft::{BroughtBack, Change, Counts, Diff, Draft, DraftFault, DraftNotice, DraftState, Kind, Named, OpenDraft, Scope, Why};
pub use edit::Edit;
pub use error::{Error, Problem, Reason, Result};
pub use order::Slot;
pub use read::Reader;
pub use reminder::Rang;
pub(crate) use reminder::{moment, rings_sql};
pub use step::{Origin, State, Step};
pub use table::{link, Row, Table};
pub use undo::{LostTag, Reverted, TakenBack, Was};

use jiff::tz::TimeZone;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// The workspace's file inside the directory the host passes.
const FILE: &str = "workspace.db";

type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;
type NewId = Arc<dyn Fn() -> String + Send + Sync>;
type Zone = Arc<dyn Fn() -> TimeZone + Send + Sync>;

/// When a change happens, and where.
#[derive(Debug, Clone)]
struct Now {
    /// In epoch milliseconds.
    ms: i64,
    /// The zone of the device.
    zone: TimeZone,
}

/// One open workspace. Several may be open on the same file, for example one in a broadcast receiver: writes take
/// turns, and a read sees the state of one moment.
pub struct Workspace {
    conn: Mutex<Connection>,
    /// Now, in epoch milliseconds.
    clock: Clock,
    /// The id of a new row.
    new_id: NewId,
    /// The zone of the device. A reminder counts in its own one; this stands in for one the device does not know.
    zone: Zone,
    /// The directory of the file; `None` in memory, where there are no drafts.
    home: Option<PathBuf>,
    /// Set for the file of a draft, which is a workspace of its own (see [`OpenDraft`]).
    copy: Option<Copy>,
    limits: draft::Limits,
    watcher: watch::Watcher,
}

/// What is different in the file of a draft.
#[derive(Debug, Clone, Copy)]
struct Copy {
    /// It holds only a part of the workspace.
    partial: bool,
}

impl Workspace {
    /// Opens the workspace in `dir` and creates what is missing. A file of a newer version is refused, unchanged. The
    /// first time in a process it also clears up after a draft that a crash has cut short; what the person should hear
    /// of that is in [`Workspace::draft_notices`].
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let mut conn = Connection::open(dir.join(FILE))?;
        schema::prepare(&mut conn, system_time())?;
        let ws = Self { home: Some(dir.canonicalize()?), ..Self::over(conn) };
        // tried again by the next draft; whoever only wants to read must not fail with it
        let _ = ws.sweep();
        Ok(ws)
    }

    /// A workspace without a file. It cannot have drafts.
    pub fn in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()?;
        schema::prepare(&mut conn, system_time())?;
        Ok(Self::over(conn))
    }

    fn over(conn: Connection) -> Self {
        Self {
            conn: Mutex::new(conn),
            clock: Arc::new(system_time),
            zone: Arc::new(TimeZone::system),
            new_id: Arc::new(|| uuid::Uuid::new_v4().to_string()),
            home: None,
            copy: None,
            limits: draft::Limits::default(),
            watcher: watch::Watcher::default(),
        }
    }

    /// Takes the time from `clock` (epoch milliseconds) instead of the system.
    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.clock = Arc::new(clock);
        self
    }

    /// Up to how many bytes of data a draft holds everything, instead of 64 MiB (`DRAFTS.md`, "A part of the workspace").
    pub fn with_draft_limit(mut self, bytes: i64) -> Self {
        self.limits.data = bytes;
        self
    }

    /// Takes the ids of new rows from `new_id`, which must give another one each time, for whoever compares what a run
    /// writes with an earlier run.
    pub fn with_ids(mut self, new_id: impl Fn() -> String + Send + Sync + 'static) -> Self {
        self.new_id = Arc::new(new_id);
        self
    }

    /// Takes the zone of the device from `zone` instead of the system.
    pub fn with_zone(mut self, zone: impl Fn() -> TimeZone + Send + Sync + 'static) -> Self {
        self.zone = Arc::new(zone);
        self
    }

    fn now(&self) -> Now {
        Now { ms: (self.clock)(), zone: (self.zone)() }
    }

    /// Runs `f` on one consistent state. `f` must not call the workspace itself.
    pub fn read<T>(&self, f: impl FnOnce(&Reader) -> Result<T>) -> Result<T> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        f(&Reader::of(&tx, self.copy.is_some_and(|copy| copy.partial))).map_err(|e| self.told(e))
    }

    /// Runs `f` as one change of the open step `step`: all of it lands, or nothing when `f` or a check fails.
    /// `f` must not call the workspace itself. A step with an open draft changes that and not the workspace: what it
    /// wrote here would stay after a no.
    pub fn edit<T>(&self, step: &str, f: impl FnOnce(&mut Edit) -> Result<T>) -> Result<T> {
        self.change(step, false, f)
    }

    /// Like [`Workspace::edit`], for a change the person has not seen a preview of. When it is one that needs a preview,
    /// nothing of it stays and the error is [`DraftFault::Needed`]: begin a draft and make the change there. That is so
    /// when the step would have changed more than three rows that were there before it (`DRAFTS.md` says what counts),
    /// or when `f` itself asks for a draft.
    pub fn edit_directly<T>(&self, step: &str, f: impl FnOnce(&mut Edit) -> Result<T>) -> Result<T> {
        self.change(step, true, f)
    }

    fn change<T>(&self, step: &str, directly: bool, f: impl FnOnce(&mut Edit) -> Result<T>) -> Result<T> {
        let now = self.now();
        self.transact(|tx| {
            step::require_open(tx, step)?;
            draft::forbid(tx, step)?;
            let mut edit = Edit::new(tx, step, now, self.new_id.as_ref(), self.copy, directly);
            let out = f(&mut edit)?;
            edit.finish()?;
            if directly && direct::changed(tx, step)? > direct::ROWS {
                return Err(DraftFault::Needed.into());
            }
            Ok(out)
        })
    }

    /// One write transaction. It takes the write lock at once, so what `f` reads cannot change before it writes; an
    /// error or a panic in `f` rolls back.
    fn transact<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let run = || {
            let mut conn = self.lock();
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let out = f(&tx)?;
            tx.commit()?;
            Ok(out)
        };
        // the lock is free again when anybody hears of it
        let (result, tables) = watch::noting(run);
        if result.is_ok() {
            self.watcher.tell(&tables);
        }
        result.map_err(|e| self.told(e))
    }

    /// The file of a draft has failures of its own.
    fn told(&self, error: Error) -> Error {
        if self.copy.is_some() { draft::in_file(error) } else { error }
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
