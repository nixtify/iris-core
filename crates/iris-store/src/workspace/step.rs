//! Steps: what one request of the person changed, and can be taken back as a whole.

use super::{Error, Result, Workspace};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

/// Undo reaches back this far or over this many steps, whichever holds more (ADR 0009, Q6).
const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;
const KEEP_STEPS: i64 = 100;

/// Who made a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Agent,
    User,
    Import,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Still collecting changes. A step the app died in stays open; it can be undone like any other.
    Open,
    Kept,
    Undone,
}

const ORIGINS: [(Origin, &str); 4] = [(Origin::Agent, "agent"), (Origin::User, "user"), (Origin::Import, "import"), (Origin::System, "system")];
const STATES: [(State, &str); 3] = [(State::Open, "open"), (State::Kept, "kept"), (State::Undone, "undone")];

fn name_of<T: PartialEq>(names: &[(T, &'static str)], value: T) -> &'static str {
    names.iter().find(|(v, _)| *v == value).map(|(_, n)| *n).expect("every value is in its table")
}

/// The schema's CHECKs let no other name in.
fn value_of<T: Copy>(names: &[(T, &'static str)], name: &str) -> rusqlite::Result<T> {
    names.iter().find(|(_, n)| *n == name).map(|(v, _)| *v).ok_or_else(|| rusqlite::types::FromSqlError::InvalidType.into())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub id: String,
    pub origin: Origin,
    /// The agent's turn it belongs to.
    pub turn_id: Option<String>,
    pub label: String,
    /// When it began, in epoch milliseconds.
    pub at: i64,
    pub state: State,
    /// What it did outside the workspace; `Null` for nothing. The store keeps it and does not look inside.
    pub effects: Value,
}

pub(super) fn load(conn: &Connection, id: &str) -> Result<Step> {
    let found = conn
        .prepare_cached("SELECT origin, turn_id, label, at, state, effects FROM step WHERE id = ?1")?
        .query_row([id], |r| {
            let step = Step {
                id: id.to_string(),
                origin: value_of(&ORIGINS, r.get_ref(0)?.as_str()?)?,
                turn_id: r.get(1)?,
                label: r.get(2)?,
                at: r.get(3)?,
                state: value_of(&STATES, r.get_ref(4)?.as_str()?)?,
                effects: Value::Null,
            };
            Ok((step, r.get::<_, Option<String>>(5)?))
        })
        .optional()?;
    let (step, effects) = found.ok_or_else(|| Error::NoStep(id.to_string()))?;
    Ok(Step { effects: effects.map_or(Ok(Value::Null), |e| serde_json::from_str(&e))?, ..step })
}

pub(super) fn require_open(conn: &Connection, id: &str) -> Result<()> {
    match load(conn, id)?.state {
        State::Open => Ok(()),
        State::Kept | State::Undone => Err(Error::StepClosed(id.to_string())),
    }
}

pub(super) fn set_state(conn: &Connection, id: &str, state: State) -> Result<()> {
    conn.execute("UPDATE step SET state = ?2 WHERE id = ?1", params![id, name_of(&STATES, state)])?;
    Ok(())
}

/// Drops the steps undo no longer reaches; their journal goes with them.
fn tidy(conn: &Connection, now: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM step WHERE at < ?1 AND n NOT IN (SELECT n FROM step ORDER BY n DESC LIMIT ?2)",
        [now.saturating_sub(KEEP_MS), KEEP_STEPS],
    )?;
    Ok(())
}

impl Workspace {
    /// Begins a step and returns its id. It stays open, also across a restart, until [`Workspace::end_step`].
    pub fn begin_step(&self, origin: Origin, turn_id: Option<&str>, label: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = (self.clock)();
        self.transact(|tx| {
            tx.execute(
                "INSERT INTO step(id, origin, turn_id, label, at, state) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, name_of(&ORIGINS, origin), turn_id, label, now, name_of(&STATES, State::Open)],
            )?;
            Ok(())
        })?;
        Ok(id)
    }

    /// Ends a step. One that changed nothing is dropped; the answer says whether there is something to undo.
    pub fn end_step(&self, id: &str) -> Result<bool> {
        let now = (self.clock)();
        self.transact(|tx| {
            let step = load(tx, id)?;
            let changed: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM journal WHERE step_id = ?1)", [id], |r| r.get(0))?;
            let kept = changed || !step.effects.is_null();
            match step.state {
                State::Open if kept => set_state(tx, id, State::Kept)?,
                State::Open => {
                    tx.execute("DELETE FROM step WHERE id = ?1", [id])?;
                }
                State::Kept | State::Undone => {}
            }
            tidy(tx, now)?;
            Ok(kept && step.state != State::Undone)
        })
    }

    /// Records what an open step did outside the workspace, replacing what was recorded before.
    pub fn set_effects(&self, id: &str, effects: &Value) -> Result<()> {
        self.transact(|tx| {
            require_open(tx, id)?;
            let json = (!effects.is_null()).then(|| effects.to_string());
            tx.execute("UPDATE step SET effects = ?2 WHERE id = ?1", params![id, json])?;
            Ok(())
        })
    }

    pub fn step(&self, id: &str) -> Result<Step> {
        load(&self.lock(), id)
    }
}
