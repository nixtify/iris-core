//! The conversations: topics, conversations and their messages in one SQLite file that only the core opens
//! (`docs/adr/0009`, decision 8).
//!
//! Messages are kept as the person saw them, only on the device. They are written once and never changed, but for how
//! far an interrupted answer was heard. There is no journal and no undo: what is deleted is gone, from the search index
//! and from the bytes of the file too.

mod after;
mod error;
mod forget;
mod lookup;
mod message;
mod read;
mod taken;
mod told;
mod topics;
mod words;
mod write;

pub use after::{Case, Fault, Made, MadeTopic, Place, MAX_ATTEMPTS};
pub use error::{Error, Result, Table};
pub use message::{Completion, Content, Message, Omitted, Role, Source, MAX_RESULT, NO_ACTION};
pub use read::{Conversation, Page, Processed, Reader, Scope, Topic};
pub use taken::{By, Recall, TakenUp, MAX_RECALLED};
pub use topics::{Digest, TopicDigest, MAX_TITLE};
pub use write::{Writer, PAUSE_MS};

use crate::database::{self, BUSY};
use rusqlite::{Connection, TransactionBehavior};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The file of the conversations inside the directory the host passes.
const FILE: &str = "history.db";

/// One script per version (see [`database::prepare`]).
const MIGRATIONS: [&str; 4] = [
    include_str!("history/schema_v1.sql"),
    include_str!("history/schema_v2.sql"),
    include_str!("history/schema_v3.sql"),
    include_str!("history/schema_v4.sql"),
];

type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

/// The open history. Several may be open on the same file, such as the chat and the assistant's window: writes take
/// turns, and a read sees the state of one moment.
pub struct History {
    inner: Mutex<Inner>,
    /// Now, in epoch milliseconds.
    clock: Clock,
}

struct Inner {
    conn: Connection,
    traces: Traces,
}

/// Where the text of something deleted may still stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Traces {
    Nowhere,
    /// The file has been rewritten without it, but not over its old pages yet.
    Log,
    File,
}

impl History {
    /// Opens the history in `dir` and creates what is missing. A file of a newer version is refused, unchanged.
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        Self::with(Connection::open(dir.join(FILE))?)
    }

    /// A history that leaves no file behind, for when the person does not want one kept.
    pub fn in_memory() -> Result<Self> {
        Self::with(Connection::open_in_memory()?)
    }

    fn with(mut conn: Connection) -> Result<Self> {
        database::prepare(&mut conn, &MIGRATIONS, |_| Ok::<_, Error>(()))?;
        // Deleted text is overwritten with zeros at once, instead of only being marked as free. That does not reach
        // everything: when SQLite spreads rows over other pages, their old copies stay in the free part of the page.
        conn.pragma_update_and_check(None, "secure_delete", true, |_| Ok(()))?;
        // rewriting the file would otherwise put a copy of all conversations into a temporary one
        conn.pragma_update(None, "temp_store", "memory")?;
        // the app may have died between a deletion and its clearing up
        let pending: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM traces)", [], |r| r.get(0))?;
        let mut inner = Inner { conn, traces: if pending { Traces::File } else { Traces::Nowhere } };
        // tried again by the next deletion; whoever only wants to read must not fail with it
        let _ = inner.clear_traces(Duration::ZERO);
        Ok(Self { inner: Mutex::new(inner), clock: Box::new(system_time) })
    }

    /// Takes the time from `clock` (epoch milliseconds) instead of the system.
    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    /// Runs `f` on one consistent state. `f` must not call the history itself.
    pub fn read<T>(&self, f: impl FnOnce(&Reader) -> Result<T>) -> Result<T> {
        let mut inner = self.lock();
        let tx = inner.conn.transaction()?;
        f(&Reader::new(&tx))
    }

    /// Runs `f` as one change: all of it is kept when this returns, or nothing when `f` fails or panics. It takes the
    /// write lock at once, so what `f` reads cannot change before it writes. `f` must not call the history itself.
    ///
    /// After a deletion it also rewrites the file, which takes longer the more there is in it.
    pub fn write<T>(&self, f: impl FnOnce(&mut Writer) -> Result<T>) -> Result<T> {
        let mut inner = self.lock();
        let tx = inner.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut writer = Writer::new(&tx, (self.clock)());
        let out = f(&mut writer)?;
        let forgot = writer.forgot;
        if forgot {
            tx.execute("INSERT INTO traces DEFAULT VALUES", [])?;
        }
        tx.commit()?;
        // The change is kept, so what fails from here on is no failure of the change ([`History::has_traces`]).
        if forgot {
            inner.traces = Traces::File;
            let _ = inner.clear_traces(BUSY);
        } else if inner.traces == Traces::Log {
            let _ = inner.clear_traces(Duration::ZERO);
        }
        Ok(out)
    }

    /// Whether the text of something deleted may still stand in the bytes of the file, although nothing finds it any
    /// more: the disk was full, or somebody read for longer than a deletion waits. The next deletion and the next start
    /// try again, and so does every change when only a reader was in the way.
    pub fn has_traces(&self) -> bool {
        self.lock().traces != Traces::Nowhere
    }

    /// A panic inside a transaction has rolled it back while unwinding, so the connection is still good.
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Inner {
    /// Rewrites the file without what was deleted, then moves the write-ahead log over the old pages and empties it. The
    /// latter takes a moment in which no other connection reads; `wait` is how long to wait for others.
    fn clear_traces(&mut self, wait: Duration) -> rusqlite::Result<()> {
        if self.traces == Traces::Nowhere {
            return Ok(());
        }
        self.conn.busy_timeout(wait)?;
        let cleared = self.rewrite();
        self.conn.busy_timeout(BUSY)?;
        cleared
    }

    fn rewrite(&mut self) -> rusqlite::Result<()> {
        // another connection may delete something meanwhile, and clears up after that itself
        let last: Option<i64> = self.conn.query_row("SELECT max(id) FROM traces", [], |r| r.get(0))?;
        if self.traces == Traces::File {
            self.conn.execute_batch("VACUUM")?;
            self.traces = Traces::Log;
        }
        let busy: bool = self.conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
        if !busy {
            self.traces = Traces::Nowhere;
            self.conn.execute("DELETE FROM traces WHERE id <= ?1", [last])?;
        }
        Ok(())
    }
}

fn system_time() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests;
