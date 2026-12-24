//! Items of a list and their subtasks.

use super::content::{Content, Due, DueTime};
use super::target::{Spot, Target};
use super::tree;
use crate::refusal::{Error, Refusal, Result};
use crate::rows::{columns, reorder_row};
use crate::workspace::{Edit, Reader, Slot, Table};
use rusqlite::{Params, Row};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub list_id: String,
    /// `None` above all sections, and for a subtask, which is where its parent is.
    pub section_id: Option<String>,
    /// The item this one is a subtask of.
    pub parent_id: Option<String>,
    pub content: Content,
    /// When it was done; `None` while it is open.
    pub completed_at: Option<i64>,
    pub created_at: i64,
    pub modified_at: i64,
}

impl Item {
    /// The items that `rest` (a condition and an order) selects.
    pub(super) fn select(r: &Reader, rest: &str, params: impl Params) -> Result<Vec<Self>> {
        let sql = format!(
            "SELECT id, list_id, section_id, parent_id, title, description, due_date, due_time, due_zone, priority, place_id,
                quantity, unit, remark, completed_at, created_at, modified_at FROM task {rest}"
        );
        Ok(r.rows(&sql, params, Self::from_row)?)
    }

    fn from_row(r: &Row) -> rusqlite::Result<Self> {
        let text = |i| Ok::<_, rusqlite::Error>(r.get::<_, Option<String>>(i)?.unwrap_or_default());
        let time = r.get::<_, Option<String>>(7)?.zip(r.get(8)?).map(|(time, zone)| DueTime { time, zone });
        let content = Content {
            title: r.get(4)?,
            description: text(5)?,
            due: r.get::<_, Option<String>>(6)?.map(|date| Due { date, time }),
            priority: r.get(9)?,
            place_id: r.get(10)?,
            quantity: r.get(11)?,
            unit: text(12)?,
            remark: text(13)?,
        };
        Ok(Self {
            id: r.get(0)?,
            list_id: r.get(1)?,
            section_id: r.get(2)?,
            parent_id: r.get(3)?,
            content,
            completed_at: r.get(14)?,
            created_at: r.get(15)?,
            modified_at: r.get(16)?,
        })
    }
}

pub fn get(r: &Reader, id: &str) -> Result<Item> {
    if let Some(item) = Item::select(r, "WHERE id = ?1", [id])?.pop() {
        return Ok(item);
    }
    // an error of its own when the draft of a part does not have it
    r.get(Table::Task, id)?;
    Err(Refusal::not_found("id", id).into())
}

/// The ids of the subtasks of an item and of theirs, each after the one it belongs to.
pub fn below(r: &Reader, id: &str) -> Result<Vec<String>> {
    tree::below(r, id)
}

/// Adds an item behind the others at `target` and returns its id. A subtask opens the items above it again.
pub fn create(e: &mut Edit, target: Target, content: &Content) -> Result<String> {
    let spot = target.spot(e, None)?;
    insert(e, &spot, content)
}

/// Adds several items in their order and returns their ids: all of them, or none when one is refused, which the
/// refusal names by its number, counted from 0 (`items[14].unit`).
pub fn create_all(e: &mut Edit, target: Target, items: &[Content]) -> Result<Vec<String>> {
    let spot = target.spot(e, None)?;
    let add = |(n, content)| {
        insert(e, &spot, content).map_err(|error| match error {
            Error::Refused(refusal) => refusal.within(&format!("items[{n}]")).into(),
            error => error,
        })
    };
    items.iter().enumerate().map(add).collect()
}

fn insert(e: &mut Edit, spot: &Spot, content: &Content) -> Result<String> {
    let mut row = content.columns()?;
    row.extend(spot.columns());
    let id = e.insert(Table::Task, row)?;
    if let Some(parent) = &spot.parent_id {
        reopen(e, parent)?;
    }
    Ok(id)
}

/// Changes an item to what `change` makes of it.
pub fn update(e: &mut Edit, id: &str, change: impl FnOnce(&mut Content)) -> Result<()> {
    let mut content = get(e, id)?.content;
    change(&mut content);
    Ok(e.update(Table::Task, id, content.columns()?)?)
}

/// Moves an item with its subtasks to `target`, behind what is there; one that is there already keeps its place. A
/// subtask that moves on its own is at the top level afterwards, unless `target` is an item. An open item opens the
/// items above it again.
pub fn move_to(e: &mut Edit, id: &str, target: Target) -> Result<()> {
    let item = get(e, id)?;
    let spot = target.spot(e, Some(id))?;
    let below = tree::below(e, id)?;
    e.update(Table::Task, id, spot.columns())?;
    if spot.list_id != item.list_id {
        for subtask in below {
            e.update(Table::Task, &subtask, columns([("list_id", spot.list_id.as_str().into())]))?;
        }
    }
    match &spot.parent_id {
        Some(parent) if item.completed_at.is_none() => reopen(e, parent).map(drop),
        _ => Ok(()),
    }
}

/// Puts an item at another place in the manual order of its section, or of its parent's subtasks.
pub fn reorder(e: &mut Edit, id: &str, slot: Slot) -> Result<()> {
    reorder_row(e, Table::Task, id, slot)
}

/// Marks an item and all its subtasks as done. Returns the ids of those that were open; they are what changed.
pub fn complete(e: &mut Edit, id: &str) -> Result<Vec<String>> {
    e.need(Table::Task, id)?;
    let mut ids = vec![id.to_string()];
    ids.extend(tree::below(e, id)?);
    let now = e.now();
    mark(e, ids, Some(now))
}

/// Opens an item again, and the items above it: they are not done while something below them is open. Returns the ids
/// of those that were done.
pub fn reopen(e: &mut Edit, id: &str) -> Result<Vec<String>> {
    e.need(Table::Task, id)?;
    let ids = tree::upwards(e, id)?;
    mark(e, ids, None)
}

/// Those that are done already keep the time when that was.
fn mark(e: &mut Edit, ids: Vec<String>, completed_at: Option<i64>) -> Result<Vec<String>> {
    let mut changed = Vec::new();
    for id in ids {
        if e.need(Table::Task, &id)?["completed_at"].is_null() == completed_at.is_some() {
            e.update(Table::Task, &id, columns([("completed_at", Value::from(completed_at))]))?;
            changed.push(id);
        }
    }
    Ok(changed)
}

/// Deletes items: all of them, or none when one is refused, which the refusal names by its number, counted from 0
/// (`ids[2]`). An item with subtasks that are not among `ids` is refused with their number, unless `with_subtasks` says
/// that they go too. Returns how many items went.
pub fn delete(e: &mut Edit, ids: &[&str], with_subtasks: bool) -> Result<usize> {
    let mut gone = BTreeSet::new();
    let mut order = Vec::new();
    for (n, id) in ids.iter().enumerate() {
        let field = format!("ids[{n}]");
        let Some(row) = e.get(Table::Task, id)? else { return Err(Refusal::not_found(&field, id).into()) };
        let below = tree::below(e, id)?;
        let unnamed = below.iter().filter(|subtask| !ids.contains(&subtask.as_str())).count();
        if unnamed > 0 && !with_subtasks {
            let name = row["title"].as_str().unwrap_or_default().to_string();
            return Err(Refusal::NotEmpty { field, name, content: BTreeMap::from([(Table::Task, unnamed)]) }.into());
        }
        // subtasks before their parents, which cannot go as long as something points at them
        for id in below.into_iter().rev().chain([id.to_string()]) {
            if gone.insert(id.clone()) {
                order.push(id);
            }
        }
    }
    for id in &order {
        e.delete(Table::Task, id)?;
    }
    Ok(order.len())
}
