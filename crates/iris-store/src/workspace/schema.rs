//! Opening the file: its version, its settings, its migrations.

use super::{Error, Result};
use rusqlite::{Connection, ErrorCode, TransactionBehavior};
use std::time::{Duration, Instant};

/// One script per version; the script at index `n` brings version `n` to `n + 1`. A script never changes once
/// released. One that changes a data table also brings the row images in `journal` along, or undo of older steps
/// would compare rows of two shapes, and it comes with a test that opens a file of the version before.
const MIGRATIONS: [&str; 1] = [include_str!("schema_v1.sql")];

/// The version this build reads and writes (`PRAGMA user_version`).
pub(super) const VERSION: i64 = MIGRATIONS.len() as i64;

/// How long a write waits for another connection's write.
const BUSY: Duration = Duration::from_secs(5);

pub(super) fn prepare(conn: &mut Connection) -> Result<()> {
    conn.busy_timeout(BUSY)?;
    // before anything that writes: switching to WAL already changes the file
    version(conn)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    // WAL lets a second connection read during a write. FULL syncs every commit: after `import_legacy` the host
    // deletes its own rows, so a commit that was reported must survive a power cut.
    use_wal(conn)?;
    conn.pragma_update(None, "synchronous", "full")?;
    migrate(conn)
}

/// Switches the file to WAL. While others open the new file at the same moment, SQLite answers "busy" at once instead of
/// waiting: the switch already holds a read lock when it asks for the exclusive one, and two that waited like that would
/// wait for each other. Trying again is safe, because a failed switch has let go of its lock.
fn use_wal(conn: &Connection) -> Result<()> {
    let give_up = Instant::now() + BUSY;
    loop {
        match conn.pragma_update_and_check(None, "journal_mode", "wal", |_| Ok(())) {
            Err(e) if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) && Instant::now() < give_up => {
                std::thread::sleep(Duration::from_millis(5));
            }
            result => return Ok(result?),
        }
    }
}

fn migrate(conn: &mut Connection) -> Result<()> {
    if version(conn)? == MIGRATIONS.len() {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // read again under the write lock: another connection may have migrated in the meantime
    for script in &MIGRATIONS[version(&tx)?..] {
        tx.execute_batch(script)?;
    }
    tx.pragma_update(None, "user_version", VERSION)?;
    Ok(tx.commit()?)
}

/// The file's version, as an index into [`MIGRATIONS`]; a file this build does not know is an error.
fn version(conn: &Connection) -> Result<usize> {
    let found: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    usize::try_from(found).ok().filter(|v| *v <= MIGRATIONS.len()).ok_or(Error::UnknownVersion { found, known: VERSION })
}
