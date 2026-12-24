//! The versions of the workspace's file, and how it is opened ([`database::prepare`]).

use super::{draft, Error, Now, Result};
use crate::database::{self, BUSY};
use jiff::tz::TimeZone;
use rusqlite::Connection;

/// One script per version. One that changes a data table also brings the row images in `journal` along, or undo of older
/// steps would compare rows of two shapes.
pub(super) const MIGRATIONS: [&str; 4] = [
    include_str!("schema_v1.sql"),
    include_str!("schema_v2.sql"),
    include_str!("schema_v3.sql"),
    include_str!("schema_v4.sql"),
];

/// The version this build reads and writes (`PRAGMA user_version`).
pub(super) const VERSION: i64 = MIGRATIONS.len() as i64;

/// `now` is for a draft that a migration ends.
pub(super) fn prepare(conn: &mut Connection, now: i64) -> Result<()> {
    prepare_with(conn, &MIGRATIONS, now)
}

/// [`prepare`] with other scripts, for a test that needs a version after this one.
pub(super) fn prepare_with(conn: &mut Connection, scripts: &[&str], now: i64) -> Result<()> {
    // the file of a draft has the tables of before
    database::prepare(conn, scripts, |tx| draft::outdated(tx, &Now { ms: now, zone: TimeZone::system() }))
}

/// Settings for the file of a draft, which must be of this version. It stays without WAL, so that it is one file.
pub(super) fn prepare_copy(conn: &Connection) -> Result<()> {
    conn.busy_timeout(BUSY)?;
    let found = database::version::<Error>(conn, &MIGRATIONS)? as i64;
    if found != VERSION {
        return Err(Error::UnknownVersion { found, known: VERSION });
    }
    conn.pragma_update(None, "foreign_keys", true)?;
    Ok(conn.pragma_update(None, "synchronous", "full")?)
}

/// Creates the tables of this version in a new file.
pub(super) fn create(conn: &Connection) -> Result<()> {
    MIGRATIONS.iter().try_for_each(|script| conn.execute_batch(script))?;
    Ok(conn.pragma_update(None, "user_version", VERSION)?)
}
