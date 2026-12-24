//! What a person says of a reminder.

use crate::refusal::{Refusal, Result};
use crate::rows::{columns, known_zone};
use crate::text::clean_name;
use crate::workspace;

pub(super) const TITLE_MAX: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    /// One line, 1 to 500 characters. `None` for one that is called like what it is about.
    pub title: Option<String>,
    pub about: Option<About>,
    pub when: When,
    /// The code of an [`iris_core::time::Repeat`], empty for once. Only with [`When::At`].
    pub repeat: String,
}

/// What a reminder is about, by id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum About {
    Item(String),
    List(String),
    Note(String),
}

/// When a reminder rings for the first time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    /// At a time that belongs to a zone, so that it stays the same moment when the person travels. Where the clocks skip
    /// it, it rings that much later, and a repetition goes back to it the next time.
    At {
        /// `YYYY-MM-DD`.
        date: String,
        /// `HH:MM` or `HH:MM:SS`.
        time: String,
        /// The IANA name of the zone.
        zone: String,
    },
    /// So many minutes before the item it is about is due, up to 366 days, 0 for right then. It moves with the item.
    BeforeDue { minutes: i64 },
}

impl About {
    /// The column that points at it, and the id.
    pub(super) fn column(&self) -> (&'static str, &str) {
        match self {
            About::Item(id) => ("task_id", id),
            About::List(id) => ("list_id", id),
            About::Note(id) => ("note_id", id),
        }
    }
}

impl Content {
    /// A reminder that stands alone and rings once.
    pub fn at(title: &str, date: &str, time: &str, zone: &str) -> Self {
        let when = When::At { date: date.into(), time: time.into(), zone: zone.into() };
        Self { title: Some(title.into()), about: None, when, repeat: String::new() }
    }

    /// Whether the two ring at the same times, as far as a person has said.
    pub(super) fn rings_like(&self, other: &Self) -> bool {
        let item = |content: &Self| content.about.clone().filter(|about| matches!(about, About::Item(_)));
        (&self.when, &self.repeat, item(self)) == (&other.when, &other.repeat, item(other))
    }

    /// The columns as they are stored.
    pub(super) fn columns(&self) -> Result<workspace::Row> {
        let title = self.title.as_ref().map(|title| clean_name(title, TITLE_MAX)).transpose().map_err(|fault| Refusal::name("title", fault))?;
        let about = |column: &str| self.about.as_ref().map(About::column).filter(|(c, _)| *c == column).map(|(_, id)| id);
        let (at, before) = match &self.when {
            When::At { date, time, zone } => (Some((date.as_str(), time.as_str(), known_zone(zone, "zone")?)), None),
            // so far that the negative cannot be written, it is too far for the schema as well
            When::BeforeDue { minutes } => (None, Some(minutes.checked_neg().ok_or_else(|| Refusal::invalid("offset_min"))?)),
        };
        Ok(columns([
            ("title", title.into()),
            ("task_id", about("task_id").into()),
            ("list_id", about("list_id").into()),
            ("note_id", about("note_id").into()),
            ("date", at.as_ref().map(|(date, ..)| *date).into()),
            ("time", at.as_ref().map(|(_, time, _)| *time).into()),
            ("zone", at.as_ref().map(|(.., zone)| zone.as_str()).into()),
            ("offset_min", before.into()),
            ("repeat", self.repeat.as_str().into()),
        ]))
    }

    /// From the columns title, task_id, list_id, note_id, date, time, zone, offset_min and repeat at 1 to 9.
    pub(super) fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Self> {
        let about = [About::Item, About::List, About::Note].into_iter().zip(2..);
        let about = about.map(|(kind, column)| Ok(r.get::<_, Option<String>>(column)?.map(kind))).collect::<rusqlite::Result<Vec<_>>>()?;
        let when = match r.get::<_, Option<i64>>(8)? {
            Some(offset) => When::BeforeDue { minutes: -offset },
            None => When::At { date: r.get(5)?, time: r.get(6)?, zone: r.get(7)? },
        };
        Ok(Self { title: r.get(1)?, about: about.into_iter().flatten().next(), when, repeat: r.get(9)? })
    }
}
