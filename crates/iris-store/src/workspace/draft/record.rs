//! The row in the main file that says there is a draft. It decides: a draft's file without it means nothing.

use super::{DraftFault, Scope};
use crate::workspace::{Error, Result};
use rusqlite::{params, Connection, OptionalExtension};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftState {
    /// Half built. It is never committed, and a start of the app gives it up.
    Building,
    /// Frozen, and waiting for the person, across restarts and for as long as they like.
    Previewing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub id: String,
    /// The step it belongs to, which stays open until the draft is decided.
    pub step_id: String,
    pub state: DraftState,
    /// Counts the previews, from 1.
    pub revision: i64,
    /// The part of the workspace it holds, `None` for all of it.
    pub scope: Option<Scope>,
    pub created_at: i64,
}

pub(super) fn load(conn: &Connection) -> Result<Option<Draft>> {
    let mut stmt = conn.prepare_cached("SELECT id, step_id, state, revision, scope, created_at FROM draft")?;
    let row = stmt
        .query_row([], |r| {
            let state = if r.get_ref(2)?.as_str()? == "building" { DraftState::Building } else { DraftState::Previewing };
            let scope: Option<String> = r.get(4)?;
            Ok((Draft { id: r.get(0)?, step_id: r.get(1)?, state, revision: r.get(3)?, scope: None, created_at: r.get(5)? }, scope))
        })
        .optional()?;
    let Some((draft, scope)) = row else { return Ok(None) };
    Ok(Some(Draft { scope: scope.map(|json| Scope::from_json(&json)).transpose()?, ..draft }))
}

pub(super) fn need(conn: &Connection, id: &str) -> Result<Draft> {
    load(conn)?.filter(|draft| draft.id == id).ok_or_else(|| DraftFault::Gone.into())
}

/// The draft, if it waits for a decision about this revision.
pub(super) fn previewed(conn: &Connection, id: &str, revision: Option<i64>) -> Result<Draft> {
    let draft = need(conn, id)?;
    if draft.state != DraftState::Previewing || revision.is_some_and(|r| r != draft.revision) {
        return Err(DraftFault::State.into());
    }
    Ok(draft)
}

/// `id` is also that of the step that holds what was withdrawn.
pub(super) fn add(conn: &Connection, id: &str, step: &str, scope: Option<&Scope>, now: i64) -> Result<Draft> {
    conn.execute(
        "INSERT INTO draft(id, step_id, state, scope, created_at) VALUES (?1, ?2, 'building', ?3, ?4)",
        params![id, step, scope.map(Scope::to_json), now],
    )?;
    need(conn, id)
}

pub(super) fn freeze(conn: &Connection, id: &str) -> Result<Draft> {
    let changed = conn.execute("UPDATE draft SET state = 'previewing', revision = revision + 1 WHERE id = ?1 AND state = 'building'", [id])?;
    if changed == 0 {
        need(conn, id)?;
        return Err(DraftFault::State.into());
    }
    need(conn, id)
}

pub(super) fn resume(conn: &Connection, id: &str) -> Result<Draft> {
    conn.execute("UPDATE draft SET state = 'building' WHERE id = ?1", [id])?;
    need(conn, id)
}

/// Removes the row and the step with what was withdrawn.
pub(super) fn remove(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM draft WHERE id = ?1", [id])?;
    conn.execute("DELETE FROM step WHERE id = ?1", [id])?;
    Ok(())
}

/// Whether the step has a draft that is not decided.
pub(in crate::workspace) fn waits(conn: &Connection, step: &str) -> Result<bool> {
    Ok(conn.prepare_cached("SELECT 1 FROM draft WHERE step_id = ?1")?.exists([step])?)
}

/// Refuses to change the workspace for a step, or to take the step back, while its draft is open: what it does belongs in
/// there, and the commit needs what it did.
pub(in crate::workspace) fn forbid(conn: &Connection, step: &str) -> Result<()> {
    if waits(conn, step)? { Err(Error::Draft(DraftFault::Exists)) } else { Ok(()) }
}
