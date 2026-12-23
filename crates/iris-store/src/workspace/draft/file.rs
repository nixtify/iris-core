//! The draft's file: `drafts/<id>.db` beside the workspace. While it is being copied it ends in `.tmp`, so a file under
//! its final name is always whole.

use super::{directory, Draft, DraftFault, Limits};
use crate::workspace::{schema, step, Copy, Error, Result, Workspace};
use rusqlite::{Connection, OpenFlags};
use std::fs::File;
use std::path::{Path, PathBuf};

fn path(home: &Path, id: &str) -> PathBuf {
    directory(home).join(format!("{id}.db"))
}

pub(super) fn unfinished(home: &Path, id: &str) -> PathBuf {
    directory(home).join(format!("{id}.db.tmp"))
}

/// Gives a finished copy its name. Afterwards it survives a power cut under that name.
pub(super) fn finish(home: &Path, id: &str) -> Result<()> {
    let unfinished = unfinished(home, id);
    File::open(&unfinished)?.sync_all()?;
    std::fs::rename(unfinished, path(home, id))?;
    // where a directory cannot be opened as a file, the system has no such call either
    if let Ok(directory) = File::open(directory(home)) {
        directory.sync_all()?;
    }
    Ok(())
}

pub(super) fn open(home: &Path, draft: &Draft, limits: Limits) -> Result<Workspace> {
    let path = path(home, &draft.id);
    if !path.try_exists()? {
        return Err(DraftFault::Lost.into());
    }
    let open = || -> Result<Connection> {
        // never creates one: an empty file would look like a draft that deletes nothing and has nothing
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        schema::prepare_copy(&conn)?;
        if let Some(pages) = limits.pages {
            conn.pragma_update(None, "max_page_count", pages)?;
        }
        step::load(&conn, &draft.step_id)?;
        Ok(conn)
    };
    let conn = open().map_err(|error| match error {
        Error::UnknownVersion { .. } | Error::NoStep(_) => DraftFault::Lost.into(),
        error => super::fault::in_file(error),
    })?;
    Ok(Workspace { copy: Some(Copy { partial: draft.scope.is_some() }), ..Workspace::over(conn) })
}

/// Deletes what there is of the draft's files. What cannot be deleted now is deleted with the next start.
pub(super) fn remove(home: &Path, id: &str) {
    for path in [path(home, id), unfinished(home, id)] {
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(with_journal(path));
    }
}

/// Deletes every file in the directory that does not belong to the draft `keep`.
pub(super) fn remove_others(home: &Path, keep: Option<&str>) -> Result<()> {
    let entries = match std::fs::read_dir(directory(home)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    let keep: Vec<PathBuf> = keep.map(|id| path(home, id)).into_iter().flat_map(|path| [path.clone(), with_journal(path)]).collect();
    for entry in entries {
        let path = entry?.path();
        if path.is_file() && !keep.contains(&path) {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// The name SQLite gives the journal of a file.
fn with_journal(path: PathBuf) -> PathBuf {
    let mut name = path.into_os_string();
    name.push("-journal");
    name.into()
}
