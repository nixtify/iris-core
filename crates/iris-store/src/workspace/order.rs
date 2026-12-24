//! The manual order: an integer `position` with gaps, for every table that has one. A move takes the middle between
//! its new neighbours and so writes one row; only when no gap is left are the siblings renumbered.

use super::read::Param;
use super::{Error, Reader, Result, Row, Table};
use rusqlite::params_from_iter;
use serde_json::Value;

pub(super) const GAP: i64 = 1024;

/// Where a row goes among its siblings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot<'a> {
    First,
    Last,
    /// Right behind this sibling.
    After(&'a str),
}

impl<'a> Slot<'a> {
    pub(super) fn behind(prev: Option<&'a str>) -> Self {
        prev.map_or(Slot::First, Slot::After)
    }
}

/// The columns in which a row and its siblings agree; `None` for a table without manual order.
/// Subtasks are ordered below their parent, whatever section they are in.
pub(super) fn group(table: Table, row: &Row) -> Option<&'static [&'static str]> {
    match table {
        Table::Folder => Some(&["parent_id"]),
        Table::Note => Some(&["folder_id"]),
        Table::List => Some(&[]),
        Table::Section => Some(&["list_id"]),
        Table::Task if row.get("parent_id").is_some_and(|v| !v.is_null()) => Some(&["parent_id"]),
        Table::Task => Some(&["parent_id", "list_id", "section_id"]),
        Table::Tag | Table::NoteTag | Table::Place | Table::TaskTag | Table::Reminder => None,
    }
}

/// The siblings a row stands among, as a text to compare and to keep: the values it shares with them.
pub(super) fn group_id(table: Table, row: &Row) -> Option<String> {
    let shared = group(table, row)?.iter().map(|c| row.get(*c).cloned().unwrap_or_default());
    Some(Value::from_iter(shared).to_string())
}

/// Whether two states of a row stand among the same siblings.
pub(super) fn same_group(table: Table, a: &Row, b: &Row) -> bool {
    group_id(table, a) == group_id(table, b)
}

/// Id and position of the siblings of `row`, without the row itself, that `rest` (a condition and an order) selects.
/// `rest` finds the parameters `more` as `?1` and following.
fn select(reader: &Reader, table: Table, row: &Row, more: &[Value], rest: &str) -> Result<Vec<(String, i64)>> {
    let columns = group(table, row).ok_or(Error::Column { table, column: "position".into() })?;
    let own = Value::String(table.id_of(row));
    let mut params: Vec<&Value> = more.iter().collect();
    params.push(&own);
    let mut sql = format!("SELECT id, position FROM {} WHERE id <> ?{}", table.name(), params.len());
    for column in columns {
        params.push(row.get(*column).unwrap_or(&Value::Null));
        sql += &format!(" AND {column} IS ?{}", params.len());
    }
    reader.rows(&format!("{sql} {rest}"), params_from_iter(params.into_iter().map(Param)), |r| Ok((r.get(0)?, r.get(1)?)))
}

/// The siblings of `row` in their order, and the row itself where it is stored among them: when all get new numbers
/// it must keep its place, or nobody could tell afterwards what it stood behind.
pub(super) fn everyone(reader: &Reader, table: Table, row: &Row) -> Result<Vec<Row>> {
    let id = table.id_of(row);
    let mut ids = select(reader, table, row, &[], "")?;
    let stored = reader.get(table, &id)?.filter(|stored| same_group(table, stored, row));
    if let Some(position) = stored.as_ref().and_then(|s| s.get("position")).and_then(Value::as_i64) {
        ids.push((id, position));
    }
    ids.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
    ids.iter().map(|(id, _)| reader.need(table, id)).collect()
}

/// The last sibling before the place `(position, id)`. The id decides between equal positions, as in every listing.
fn last_before(reader: &Reader, table: Table, row: &Row, position: i64, id: &str) -> Result<Option<String>> {
    let rest = "AND (position, id) < (?1, ?2) ORDER BY position DESC, id DESC LIMIT 1";
    Ok(select(reader, table, row, &[position.into(), id.into()], rest)?.pop().map(|(id, _)| id))
}

/// The sibling a stored row stands behind; `None` when it is first or the table has no order.
pub(super) fn previous(reader: &Reader, table: Table, row: &Row) -> Result<Option<String>> {
    let Some(position) = row.get("position").and_then(Value::as_i64) else { return Ok(None) };
    last_before(reader, table, row, position, &table.id_of(row))
}

/// Whether a stored row is in `slot` already.
pub(super) fn is_at(reader: &Reader, table: Table, row: &Row, slot: Slot) -> Result<bool> {
    let previous = previous(reader, table, row)?;
    Ok(match slot {
        Slot::First => previous.is_none(),
        Slot::After(id) => previous.as_deref() == Some(id),
        Slot::Last => previous == select(reader, table, row, &[], "ORDER BY position DESC, id DESC LIMIT 1")?.pop().map(|(id, _)| id),
    })
}

/// The position that puts `row` into `slot`, or `None` when there is no gap and the siblings need new numbers.
pub(super) fn position_at(reader: &Reader, table: Table, row: &Row, slot: Slot) -> Result<Option<i64>> {
    let one = |more: &[Value], rest: &str| Ok::<_, Error>(select(reader, table, row, more, rest)?.pop());
    let (prev, next) = match slot {
        Slot::First => (None, one(&[], "ORDER BY position, id LIMIT 1")?),
        Slot::Last => (one(&[], "ORDER BY position DESC, id DESC LIMIT 1")?, None),
        Slot::After(id) => {
            let Some(prev) = one(&[id.into()], "AND id = ?1")? else { return Err(Error::NoRow { table, id: id.to_string() }) };
            let next = one(&[prev.1.into(), id.into()], "AND (position, id) > (?1, ?2) ORDER BY position, id LIMIT 1")?;
            (Some(prev), next)
        }
    };
    Ok(match (prev.map(|p| p.1), next.map(|n| n.1)) {
        (None, None) => Some(GAP),
        (Some(prev), None) => prev.checked_add(GAP),
        (None, Some(next)) => next.checked_sub(GAP),
        (Some(prev), Some(next)) => {
            let middle = prev.midpoint(next);
            (prev < middle && middle < next).then_some(middle)
        }
    })
}

/// Where a row that undo brings back goes: behind the sibling it stood behind. If that one is gone, behind whatever
/// stands before its old position now.
pub(super) fn place_back(reader: &Reader, table: Table, row: &Row, old_prev: Option<&str>) -> Result<Back> {
    let position = row.get("position").and_then(Value::as_i64).unwrap_or(GAP);
    let id = table.id_of(row);
    let now = last_before(reader, table, row, position, &id)?;
    let free = select(reader, table, row, &[position.into()], "AND position = ?1 LIMIT 1")?.is_empty();
    if free && now.as_deref() == old_prev {
        return Ok(Back::Exactly(position));
    }
    let there = match old_prev {
        Some(prev) => !select(reader, table, row, &[prev.into()], "AND id = ?1")?.is_empty(),
        None => true,
    };
    Ok(Back::Behind(if there { old_prev.map(str::to_string) } else { now }))
}

pub(super) enum Back {
    /// The old number still means the old place.
    Exactly(i64),
    /// Behind this sibling, or first.
    Behind(Option<String>),
}
