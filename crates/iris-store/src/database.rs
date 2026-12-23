//! Opening one of the core's files, `workspace.db` or `history.db`: its version, its settings, its migrations.

use rusqlite::config::DbConfig;
use rusqlite::{Connection, ErrorCode, TransactionBehavior};
use std::time::{Duration, Instant};

/// How long a write waits for another connection's write.
pub(crate) const BUSY: Duration = Duration::from_secs(5);

/// The file is of a version this build does not know.
#[derive(Debug)]
pub(crate) struct UnknownVersion {
    pub found: i64,
    pub known: i64,
}

/// Brings the file to the version of `scripts` (`PRAGMA user_version`): the script at index `n` leads from version `n`
/// to `n + 1`. A script never changes once released, and each one after the first comes with a test that opens a file of
/// the version before. A file of a version that is not known stays as it is, down to its write-ahead log.
///
/// `migrated` runs after the scripts, in their transaction, and only when one ran.
pub(crate) fn prepare<E>(conn: &mut Connection, scripts: &[&str], migrated: impl FnOnce(&Connection) -> Result<(), E>) -> Result<(), E>
where
    E: From<rusqlite::Error> + From<UnknownVersion>,
{
    conn.busy_timeout(BUSY)?;
    // closing the last connection would otherwise move the log of a file we do not know into it
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    // before anything that writes: switching to WAL already changes the file
    version::<E>(conn, scripts)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    // WAL lets a second connection read during a write. FULL syncs every commit: what was reported as kept must survive
    // a power cut, such as after `import_legacy`, when the host deletes its own rows.
    use_wal(conn)?;
    conn.pragma_update(None, "synchronous", "full")?;
    migrate(conn, scripts, migrated)
}

/// Switches the file to WAL. While others open the new file at the same moment, SQLite answers "busy" at once instead of
/// waiting: the switch already holds a read lock when it asks for the exclusive one, and two that waited like that would
/// wait for each other. Trying again is safe, because a failed switch has let go of its lock.
fn use_wal(conn: &Connection) -> rusqlite::Result<()> {
    let give_up = Instant::now() + BUSY;
    loop {
        match conn.pragma_update_and_check(None, "journal_mode", "wal", |_| Ok(())) {
            Err(e) if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) && Instant::now() < give_up => {
                std::thread::sleep(Duration::from_millis(5));
            }
            result => return result,
        }
    }
}

fn migrate<E>(conn: &mut Connection, scripts: &[&str], migrated: impl FnOnce(&Connection) -> Result<(), E>) -> Result<(), E>
where
    E: From<rusqlite::Error> + From<UnknownVersion>,
{
    if version::<E>(conn, scripts)? == scripts.len() {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // read again under the write lock: another connection may have migrated in the meantime
    let found = version::<E>(&tx, scripts)?;
    for script in &scripts[found..] {
        tx.execute_batch(script)?;
    }
    if found < scripts.len() {
        migrated(&tx)?;
    }
    tx.pragma_update(None, "user_version", scripts.len() as i64)?;
    Ok(tx.commit()?)
}

/// The file's version, as an index into `scripts`.
pub(crate) fn version<E>(conn: &Connection, scripts: &[&str]) -> Result<usize, E>
where
    E: From<rusqlite::Error> + From<UnknownVersion>,
{
    let found: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    usize::try_from(found).ok().filter(|v| *v <= scripts.len()).ok_or_else(|| UnknownVersion { found, known: scripts.len() as i64 }.into())
}
