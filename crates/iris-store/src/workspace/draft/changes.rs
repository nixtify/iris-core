//! What a step made of the workspace, seen from its two ends: where a row was, and where it is now. The ways in between
//! are left out, because they may lead through a folder that someone else has deleted since, although nothing lies in it
//! any more.

use crate::workspace::journal::{Entry, Place, MODIFIED};
use crate::workspace::replay::Key;
use crate::workspace::table::same;
use crate::workspace::{order, Reader, Result, Row, Table};
use rusqlite::Connection;
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// What the lines of a step say about one row.
struct Way {
    /// Whether the row was there before the step.
    was: bool,
    /// The columns it changed, with the values from before; all of them if it deleted the row.
    old: Row,
    moved: bool,
    /// Whether the step's last word is a deletion.
    deleted: bool,
}

/// One line per row that `lines`, a step's journal, left different. A line has the row as it is now in `before`, because
/// that is what [`crate::workspace::replay::Replay`] writes, and as it was in `after`. Each can be written once those
/// ahead of it are: a folder comes before what lies in it, a row after its neighbour, and what goes comes last.
pub(super) fn of(conn: &Connection, lines: &[Entry]) -> Result<Vec<Entry>> {
    let reader = Reader::new(conn);
    let mut ways: BTreeMap<Key, Way> = BTreeMap::new();
    for line in lines {
        let new = || Way { was: line.before.is_some(), old: Row::new(), moved: false, deleted: false };
        let way = ways.entry((line.table, line.id.clone())).or_insert_with(new);
        for (column, value) in line.before.iter().flatten() {
            way.old.entry(column.clone()).or_insert_with(|| value.clone());
        }
        way.moved |= line.moved;
        way.deleted = line.after.is_none();
    }
    let (mut stay, mut go) = (Vec::new(), Vec::new());
    for ((table, id), way) in ways {
        match reader.get(table, &id)? {
            Some(row) => {
                let place = (depth(&reader, table, &id)?, row.get("position").and_then(Value::as_i64));
                if let Some(line) = way.to(&reader, table, id, row)? {
                    stay.push((place, line));
                }
            }
            // a tag may also be gone because the person deleted it
            None if way.was && way.deleted => go.push(Entry { table, id, before: None, after: Some(way.old), moved: false, stood: None }),
            None => {}
        }
    }
    stay.sort_by(|((depth, position), a), ((other_depth, other), b)| (a.table, depth, position, &a.id).cmp(&(b.table, other_depth, other, &b.id)));
    // where they lay before counts, because that is where they still are
    let parent = |line: &Entry| Some((line.table, line.after.as_ref()?.get("parent_id")?.as_str()?.to_string()));
    let parents: BTreeMap<Key, Key> = go.iter().filter_map(|line| Some(((line.table, line.id.clone()), parent(line)?))).collect();
    go.sort_by_cached_key(|line| {
        let above = std::iter::successors(parents.get(&(line.table, line.id.clone())), |parent| parents.get(*parent));
        Reverse((line.table, above.take(parents.len()).count()))
    });
    Ok(stay.into_iter().map(|(_, line)| line).chain(go).collect())
}

impl Way {
    /// The line that leads to `row`, `None` when that is what was there before.
    fn to(self, reader: &Reader, table: Table, id: String, row: Row) -> Result<Option<Entry>> {
        let place = |row: &Row| -> Result<Option<Place>> {
            let group = order::group_id(table, row);
            group.map(|group| Ok(Place { group, prev: order::previous(reader, table, row)? })).transpose()
        };
        if !self.was {
            let stood = place(&row)?;
            return Ok(Some(Entry { table, id, before: Some(row), after: None, moved: table.has("position"), stood }));
        }
        let content = |c: &str| !["position", MODIFIED].contains(&c);
        let changed: Vec<&String> = self.old.iter().filter(|(c, old)| content(c) && !same(old, &row[*c])).map(|(c, _)| c).collect();
        if changed.is_empty() && !self.moved {
            return Ok(None);
        }
        let belongs = |c: &String| changed.contains(&c) || c == MODIFIED && !changed.is_empty() || c == "position" && self.moved;
        let part = |row: &Row| -> Row { row.iter().filter(|(c, _)| belongs(c)).map(|(c, v)| (c.clone(), v.clone())).collect() };
        let stood = if self.moved { place(&row)? } else { None };
        Ok(Some(Entry { table, id, before: Some(part(&row)), after: Some(part(&self.old)), moved: self.moved, stood }))
    }
}

/// How many folders a folder, or how many items an item lies in.
fn depth(reader: &Reader, table: Table, id: &str) -> Result<usize> {
    if !matches!(table, Table::Folder | Table::Task) {
        return Ok(0);
    }
    let name = table.name();
    let sql = format!(
        "WITH RECURSIVE up(id) AS (
             SELECT parent_id FROM {name} WHERE id = ?1
             UNION SELECT {name}.parent_id FROM {name} JOIN up ON {name}.id = up.id)
         SELECT count(id) FROM up"
    );
    Ok(reader.rows(&sql, [id], |r| r.get(0))?.pop().unwrap_or_default())
}
