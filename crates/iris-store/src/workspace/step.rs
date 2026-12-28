//! Steps: what one request of the person changed, and can be taken back as a whole.

use super::{draft, Error, Result, Workspace};
use rusqlite::{params, Connection, Params};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

/// Undo reaches back this far or over this many steps, whichever holds more (ADR 0009, Q6).
const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;
const KEEP_STEPS: i64 = 100;

/// The workspaces in which this process has ended the steps of the last one.
static ENDED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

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
    /// What it did outside the workspace; `Null` for nothing. The store keeps it and does not look inside. An undo
    /// takes it over from the step it took back, so nobody takes it back twice.
    pub effects: Value,
    /// The step this one took back; `None` for every step that is not an undo.
    pub undoes: Option<String>,
}

/// The steps that `rest` (a condition and an order) selects.
fn select(conn: &Connection, rest: &str, params: impl Params) -> Result<Vec<Step>> {
    let mut stmt = conn.prepare_cached(&format!("SELECT id, origin, turn_id, label, at, state, effects, undoes FROM step {rest}"))?;
    let mut rows = stmt.query(params)?;
    let mut steps = Vec::new();
    while let Some(r) = rows.next()? {
        let name = |i| Ok::<_, rusqlite::Error>(r.get_ref(i)?.as_str()?);
        steps.push(Step {
            id: r.get(0)?,
            origin: value_of(&ORIGINS, name(1)?)?,
            turn_id: r.get(2)?,
            label: r.get(3)?,
            at: r.get(4)?,
            state: value_of(&STATES, name(5)?)?,
            effects: r.get::<_, Option<String>>(6)?.map_or(Ok(Value::Null), |e| serde_json::from_str(&e))?,
            undoes: r.get(7)?,
        });
    }
    Ok(steps)
}

pub(super) fn load(conn: &Connection, id: &str) -> Result<Step> {
    select(conn, "WHERE id = ?1", [id])?.pop().ok_or_else(|| Error::NoStep(id.to_string()))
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

/// Adds an open step and returns its id.
pub(super) fn begin(conn: &Connection, origin: Origin, turn: Option<&str>, label: &str, now: i64) -> Result<String> {
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO step(id, origin, turn_id, label, at, state) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, name_of(&ORIGINS, origin), turn, label, now, name_of(&STATES, State::Open)],
    )?;
    Ok(id)
}

/// Adds the step that takes `step` back. It has the origin and the label of `step`; `undoes` is what tells them apart.
pub(super) fn begin_undo(conn: &Connection, step: &Step, now: i64) -> Result<String> {
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO step(id, origin, label, at, state, undoes) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, name_of(&ORIGINS, step.origin), step.label, now, name_of(&STATES, State::Kept), step.id],
    )?;
    // an undo keeps what it took back outside, because its redo does not bring that back
    if step.undoes.is_none() {
        conn.execute("UPDATE step SET effects = (SELECT effects FROM step WHERE id = ?2) WHERE id = ?1", [&id, &step.id])?;
        conn.execute("UPDATE step SET effects = NULL WHERE id = ?1", [&step.id])?;
    }
    Ok(id)
}

/// Marks the step `id` as undone. A step, its undo, the undo of that and so on switch together: every second one stands
/// for the change and the others for its absence, so taking back any that is kept does the same.
pub(super) fn switch(conn: &Connection, id: &str) -> Result<()> {
    conn.execute(
        "WITH RECURSIVE linked(id, undoes, undone) AS (
             SELECT id, undoes, 1 FROM step WHERE id = ?1
             UNION SELECT step.id, step.undoes, 1 - undone FROM step JOIN linked ON step.undoes = linked.id OR step.id = linked.undoes)
         UPDATE step SET state = CASE (SELECT undone FROM linked WHERE linked.id = step.id) WHEN 1 THEN 'undone' ELSE 'kept' END
         WHERE id IN (SELECT id FROM linked)",
        [id],
    )?;
    Ok(())
}

/// Adds the step that holds what a draft took out of the workspace. Being undone, it counts for nothing.
pub(super) fn hide(conn: &Connection, id: &str, now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO step(id, origin, label, at, state) VALUES (?1, ?2, '', ?3, ?4)",
        params![id, name_of(&ORIGINS, Origin::System), now, name_of(&STATES, State::Undone)],
    )?;
    Ok(())
}

/// Makes the step the latest one, because what it did lands only now: "take that back" means this, and not what others
/// did while its draft waited.
pub(super) fn renew(conn: &Connection, id: &str, now: i64) -> Result<()> {
    conn.execute("UPDATE step SET n = (SELECT max(n) + 1 FROM step), at = max(at, ?2) WHERE id = ?1", params![id, now])?;
    Ok(())
}

/// Ends a step that stays although nothing of it may have been written: the yes to a draft was its end, and "take that
/// back" after it means this step, not the request before.
pub(super) fn keep(conn: &Connection, id: &str, now: i64) -> Result<()> {
    if load(conn, id)?.state == State::Open {
        set_state(conn, id, State::Kept)?;
    }
    tidy(conn, now)
}

/// Ends a step; see [`Workspace::end_step`].
pub(super) fn end(conn: &Connection, id: &str, now: i64) -> Result<bool> {
    let step = load(conn, id)?;
    let changed: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM journal WHERE step_id = ?1)", [id], |r| r.get(0))?;
    let kept = changed || !step.effects.is_null();
    match step.state {
        State::Open if kept => set_state(conn, id, State::Kept)?,
        State::Open => {
            conn.execute("DELETE FROM step WHERE id = ?1", [id])?;
        }
        State::Kept | State::Undone => {}
    }
    tidy(conn, now)?;
    Ok(kept && step.state != State::Undone)
}

/// Drops the steps undo no longer reaches; their journal goes with them. A draft waits for as long as the person likes,
/// and so do its steps. Those of the system do not use up the number: a reminder that rings every hour would.
fn tidy(conn: &Connection, now: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM step WHERE at < ?1 AND n NOT IN (SELECT n FROM step WHERE origin <> 'system' ORDER BY n DESC LIMIT ?2)
             AND id NOT IN (SELECT id FROM draft UNION SELECT step_id FROM draft)",
        [now.saturating_sub(KEEP_MS), KEEP_STEPS],
    )?;
    Ok(())
}

impl Workspace {
    /// Begins a step and returns its id. It stays open, also across a restart, until [`Workspace::end_step`].
    pub fn begin_step(&self, origin: Origin, turn_id: Option<&str>, label: &str) -> Result<String> {
        let now = (self.clock)();
        self.transact(|tx| begin(tx, origin, turn_id, label, now))
    }

    /// Ends a step. One that changed nothing is dropped; the answer says whether there is something to undo.
    /// A step whose draft is open stays open; the end of the draft ends it.
    pub fn end_step(&self, id: &str) -> Result<bool> {
        let now = (self.clock)();
        self.transact(|tx| {
            if draft::waits(tx, id)? { Ok(false) } else { end(tx, id, now) }
        })
    }

    /// The latest step of `origin` that began at `since` or later and can still be taken back: not an undo, not undone,
    /// and not a step that is still open and has done nothing so far. `except` is left out: the step of the request that asks, which must
    /// not take back itself.
    pub fn latest_step(&self, origin: Origin, since: i64, except: Option<&str>) -> Result<Option<Step>> {
        let rest = "WHERE origin = ?1 AND at >= ?2 AND id IS NOT ?3 AND undoes IS NULL AND state <> 'undone'
            AND (state = 'kept' OR effects IS NOT NULL OR EXISTS (SELECT 1 FROM journal WHERE step_id = step.id)) ORDER BY n DESC LIMIT 1";
        Ok(select(&self.lock(), rest, params![name_of(&ORIGINS, origin), since, except])?.pop())
    }

    /// The steps nobody has ended, the oldest first. After a restart these are the ones the app died in and those that
    /// wait for a confirmation.
    pub fn open_steps(&self) -> Result<Vec<Step>> {
        select(&self.lock(), "WHERE state = 'open' ORDER BY n", [])
    }

    /// Ends the steps of the agent that the last run of the app has left open, because it ended in the middle of them; they
    /// can still be taken back. Only the first call in a process does anything, and it belongs before the first turn:
    /// later an open step is one that runs or waits for the person. One with a draft stays open.
    pub fn end_orphans(&self) -> Result<()> {
        let mut ended = ENDED.lock().unwrap_or_else(PoisonError::into_inner);
        if self.home.as_ref().is_some_and(|home| ended.contains(home)) {
            return Ok(());
        }
        for step in self.open_steps()?.iter().filter(|step| step.origin == Origin::Agent) {
            self.end_step(&step.id)?;
        }
        ended.extend(self.home.clone());
        Ok(())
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

    /// Whether the step has written anything here so far.
    pub fn step_has_changed(&self, id: &str) -> Result<bool> {
        Ok(self.lock().query_row("SELECT EXISTS (SELECT 1 FROM journal WHERE step_id = ?1)", [id], |r| r.get(0))?)
    }

    pub fn step(&self, id: &str) -> Result<Step> {
        load(&self.lock(), id)
    }
}
