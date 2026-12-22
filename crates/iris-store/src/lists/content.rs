//! What a person writes into an item.

use crate::refusal::{Refusal, Result};
use crate::rows::columns;
use crate::text::{clean_name, NameFault};
use crate::workspace::Row;
use jiff::tz::TimeZone;
use serde_json::Value;

pub(super) const TITLE_MAX: usize = 500;
const UNIT_MAX: usize = 20;
const REMARK_MAX: usize = 200;

/// The fields of an item. An empty text is a field that is not set.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Content {
    /// One line, 1 to 500 characters.
    pub title: String,
    /// Markdown of any length.
    pub description: String,
    pub due: Option<Due>,
    /// 0 none, 1 low, 2 medium, 3 high.
    pub priority: i64,
    pub place_id: Option<String>,
    /// How much of it, more than 0.
    pub quantity: Option<f64>,
    /// Of what the quantity is, such as "kg", at most 20 characters.
    pub unit: String,
    /// A short note, such as "im Angebot", at most 200 characters.
    pub remark: String,
}

/// When an item is due. Without a time it is due on that day, wherever the person is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    /// `YYYY-MM-DD`.
    pub date: String,
    pub time: Option<DueTime>,
}

/// A time belongs to a zone, so that it stays the same moment when the person travels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueTime {
    /// `HH:MM`.
    pub time: String,
    /// The IANA name of the zone.
    pub zone: String,
}

impl Content {
    /// An item with a title and nothing else.
    pub fn titled(title: &str) -> Self {
        Self { title: title.into(), ..Self::default() }
    }

    /// The columns as they are stored.
    pub(super) fn columns(&self) -> Result<Row> {
        let title = clean_name(&self.title, TITLE_MAX).map_err(|fault| Refusal::name("title", fault))?;
        let description = Some(self.description.as_str()).filter(|text| !text.trim().is_empty());
        // JSON has no number for these and would make the field an empty one
        if self.quantity.is_some_and(|quantity| !quantity.is_finite()) {
            return Err(Refusal::invalid("quantity").into());
        }
        let time = self.due.as_ref().and_then(|due| due.time.as_ref());
        Ok(columns([
            ("title", title.into()),
            ("description", description.into()),
            ("due_date", self.due.as_ref().map(|due| due.date.as_str()).into()),
            ("due_time", time.map(|t| t.time.as_str()).into()),
            ("due_zone", time.map(|t| zone(&t.zone)).transpose()?.into()),
            ("priority", self.priority.into()),
            ("place_id", self.place_id.as_deref().into()),
            ("quantity", self.quantity.into()),
            ("unit", optional(&self.unit, UNIT_MAX, "unit")?),
            ("remark", optional(&self.remark, REMARK_MAX, "remark")?),
        ]))
    }
}

/// A zone under the name the database of zones has for it; a zone it does not know would make the moment unknowable.
fn zone(name: &str) -> Result<String> {
    let zone = TimeZone::get(name).ok();
    Ok(zone.as_ref().and_then(TimeZone::iana_name).ok_or_else(|| Refusal::invalid("due_zone"))?.to_string())
}

/// A line that may be left out.
fn optional(text: &str, max: usize, field: &str) -> Result<Value> {
    match clean_name(text, max) {
        Ok(text) => Ok(text.into()),
        Err(NameFault::Empty) => Ok(Value::Null),
        Err(fault) => Err(Refusal::name(field, fault).into()),
    }
}
