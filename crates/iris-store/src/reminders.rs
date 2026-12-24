//! Reminders: at a time, or so long before an item of a list is due, and once or again and again. One can be about an
//! item, a list or a note, and goes when that goes. What the workspace does with them on its own is in `REMINDERS.md` of
//! this crate; that they ring is up to the host, which asks [`due`] for the times and tells [`Workspace::rang`].
//!
//! As in [`crate::lists`], functions that change something take an [`Edit`] and those that only look a [`Reader`], and
//! none of them begins a step.
//!
//! [`Workspace::rang`]: crate::Workspace::rang

mod content;
mod import;

pub use content::{About, Content, When};
pub use import::{import, Old};

use crate::refusal::{Refusal, Result};
use crate::workspace::{rings_sql, Edit, Reader, Table};
use rusqlite::{Params, Row};

#[derive(Debug, Clone, PartialEq)]
pub struct Reminder {
    pub id: String,
    pub content: Content,
    /// What the person knows it by: its title, or that of what it is about.
    pub name: String,
    pub state: State,
    /// When it rings next, in epoch milliseconds. A time that is over means that the host has not told of it yet.
    pub next: Option<i64>,
    /// Until when the person has put it off. It may ring earlier, for the next time of one that repeats.
    pub snoozed_until: Option<i64>,
    pub created_at: i64,
    pub modified_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Open,
    /// It would ring, but its item is done. It goes on when the item is open again.
    Held,
    /// It has rung for the last time, or the person is done with it. Put off, it still rings once more.
    Over,
}

impl Reminder {
    /// The reminders that `rest` (a condition and an order) selects. `rest` may use `rings`, when one rings next.
    fn select(r: &Reader, rest: &str, params: impl Params) -> Result<Vec<Self>> {
        let sql = format!(
            "SELECT * FROM (SELECT reminder.id, reminder.title, task_id, reminder.list_id, note_id, date, time, zone, offset_min, repeat, state,
                 {} AS rings, snoozed_until, reminder.created_at, reminder.modified_at, coalesce(reminder.title, task.title, list.name, note.title) AS name
             FROM reminder LEFT JOIN task ON task.id = task_id LEFT JOIN list ON list.id = reminder.list_id LEFT JOIN note ON note.id = note_id) {rest}",
            rings_sql()
        );
        Ok(r.rows(&sql, params, Self::from_row)?)
    }

    fn from_row(r: &Row) -> rusqlite::Result<Self> {
        let state = match r.get_ref(10)?.as_str()? {
            "open" => State::Open,
            "held" => State::Held,
            _ => State::Over,
        };
        Ok(Self {
            id: r.get(0)?,
            content: Content::from_row(r)?,
            state,
            next: r.get(11)?,
            snoozed_until: r.get(12)?,
            created_at: r.get(13)?,
            modified_at: r.get(14)?,
            name: r.get(15)?,
        })
    }
}

pub fn get(r: &Reader, id: &str) -> Result<Reminder> {
    if let Some(reminder) = Reminder::select(r, "WHERE id = ?1", [id])?.pop() {
        return Ok(reminder);
    }
    // an error of its own when the draft of a part does not have it
    r.get(Table::Reminder, id)?;
    Err(Refusal::not_found("id", id).into())
}

/// All of them: first those that ring, the next one first, then the others, the newest first.
pub fn all(r: &Reader) -> Result<Vec<Reminder>> {
    Reminder::select(r, "ORDER BY rings IS NULL, rings, created_at DESC, id", [])
}

/// Those about one thing, in the order of [`all`].
pub fn of(r: &Reader, about: &About) -> Result<Vec<Reminder>> {
    let (column, id) = about.column();
    Reminder::select(r, &format!("WHERE {column} = ?1 ORDER BY rings IS NULL, rings, created_at DESC, id"), [id])
}

/// Those that ring next at `from` or later and before `until`, in epoch milliseconds, the next one first. Each is there
/// once, also one that repeats. With `from` as `None` what is over without having been told of is among them: the phone was
/// off.
pub fn due(r: &Reader, from: Option<i64>, until: Option<i64>) -> Result<Vec<Reminder>> {
    let range = [from.unwrap_or(i64::MIN), until.unwrap_or(i64::MAX)];
    Reminder::select(r, "WHERE rings >= ?1 AND rings < ?2 ORDER BY rings, id", range)
}

/// Adds a reminder and returns its id. Its first time must lie ahead, unless it repeats.
pub fn create(e: &mut Edit, content: &Content) -> Result<String> {
    let id = e.insert(Table::Reminder, content.columns()?)?;
    require_ahead(e, &id, content)?;
    Ok(id)
}

/// Changes a reminder to what `change` makes of it. When that is about when it rings, it is planned anew: a time it was put
/// off to is gone, and one that was over rings again.
pub fn update(e: &mut Edit, id: &str, change: impl FnOnce(&mut Content)) -> Result<()> {
    let old = get(e, id)?.content;
    let mut content = old.clone();
    change(&mut content);
    e.update(Table::Reminder, id, content.columns()?)?;
    if content.rings_like(&old) { Ok(()) } else { require_ahead(e, id, &content) }
}

pub fn delete(e: &mut Edit, id: &str) -> Result<()> {
    Ok(e.delete(Table::Reminder, id)?)
}

/// Puts a reminder off: it rings at `until`, in epoch milliseconds, whether it has rung already or not. One that repeats also
/// rings at its next time.
pub fn snooze(e: &mut Edit, id: &str, until: i64) -> Result<()> {
    if until <= e.now() {
        return Err(Refusal::Past { field: "until".into() }.into());
    }
    Ok(e.snooze_reminder(id, until)?)
}

/// The person is done with a reminder, and with nothing else: the item it is about stays open. One that repeats goes on
/// with its next time.
pub fn done(e: &mut Edit, id: &str) -> Result<()> {
    Ok(e.finish_reminder(id)?)
}

/// A reminder that would never ring is a mistake in the request.
fn require_ahead(r: &Reader, id: &str, content: &Content) -> Result<()> {
    if get(r, id)?.state != State::Over {
        return Ok(());
    }
    let field = if matches!(content.when, When::BeforeDue { .. }) { "offset_min" } else { "time" };
    Err(Refusal::Past { field: field.into() }.into())
}

#[cfg(test)]
mod tests;
