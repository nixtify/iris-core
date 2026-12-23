//! All lists at a glance.

use super::content::{Due, DueTime};
use super::due::overdue;
use super::list::{self, List};
use crate::refusal::Result;
use crate::workspace::Reader;
use jiff::tz::TimeZone;
use jiff::Timestamp;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overview {
    pub list: List,
    /// How many of the open items should have been done by now, subtasks included.
    pub overdue: usize,
}

/// Every list, in the order a person gave them, with what is overdue at `now` for a person in `zone`.
pub fn overview(r: &Reader, now: Timestamp, zone: &TimeZone) -> Result<Vec<Overview>> {
    let open = "SELECT list_id, due_date, due_time, due_zone FROM task WHERE completed_at IS NULL AND due_date IS NOT NULL";
    let dues = r.rows(open, [], |r| {
        let time = r.get::<_, Option<String>>(2)?.zip(r.get(3)?).map(|(time, zone)| DueTime { time, zone });
        Ok((r.get::<_, String>(0)?, Due { date: r.get(1)?, time }))
    })?;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (list, _) in dues.into_iter().filter(|(_, due)| overdue(None, Some(due), zone, now)) {
        *counts.entry(list).or_default() += 1;
    }
    let lists = list::all(r)?.into_iter().map(|list| Overview { overdue: counts.remove(&list.id).unwrap_or_default(), list });
    Ok(lists.collect())
}
