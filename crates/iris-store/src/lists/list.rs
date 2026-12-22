//! Lists themselves.

use super::sort::{Sort, SortBy};
use crate::color;
use crate::refusal::{Refusal, Result};
use crate::rows::{columns, reorder_row};
use crate::text::{clean_name, fold_name};
use crate::workspace::{Edit, Reader, Slot, Table};
use rusqlite::Params;
use std::collections::BTreeMap;

pub(super) const NAME_MAX: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    pub id: String,
    pub name: String,
    /// A key of the palette, or empty.
    pub color: String,
    pub sort: Sort,
    /// How many items are not done, subtasks included.
    pub open: usize,
    /// How many items there are, subtasks included.
    pub total: usize,
    pub created_at: i64,
    pub modified_at: i64,
}

impl List {
    /// The lists for which `condition` holds, in their manual order.
    fn select(r: &Reader, condition: &str, params: impl Params) -> Result<Vec<Self>> {
        let sql = format!(
            "SELECT id, name, color, sort, sort_desc,
                (SELECT count(*) FROM task WHERE list_id = list.id AND completed_at IS NULL),
                (SELECT count(*) FROM task WHERE list_id = list.id), created_at, modified_at
             FROM list WHERE {condition} ORDER BY position, id"
        );
        Ok(r.rows(&sql, params, |r| {
            let by = SortBy::from_name(r.get_ref(3)?.as_str()?).ok_or(rusqlite::types::FromSqlError::InvalidType)?;
            Ok(Self {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                sort: Sort { by, desc: r.get(4)? },
                open: r.get(5)?,
                total: r.get(6)?,
                created_at: r.get(7)?,
                modified_at: r.get(8)?,
            })
        })?)
    }

    pub(super) fn load(r: &Reader, id: &str) -> Result<Self> {
        Ok(Self::select(r, "id = ?1", [id])?.pop().ok_or_else(|| Refusal::not_found("list_id", id))?)
    }
}

/// Every list, in the order a person gave them.
pub fn all(r: &Reader) -> Result<Vec<List>> {
    List::select(r, "1", [])
}

/// The list called `name`, upper and lower case aside.
pub fn find(r: &Reader, name: &str) -> Result<Option<List>> {
    let name = fold_name(name.trim());
    Ok(all(r)?.into_iter().find(|list| fold_name(&list.name) == name))
}

/// Adds a list behind the others and returns its id.
pub fn create(e: &mut Edit, name: &str, color: &str, sort: Sort) -> Result<String> {
    let name = clean(name)?;
    let color = color::clean(color)?;
    let row = columns([
        ("name", name.into()),
        ("color", color.into()),
        ("sort", sort.by.name().into()),
        ("sort_desc", i64::from(sort.desc).into()),
    ]);
    Ok(e.insert(Table::List, row)?)
}

pub fn rename(e: &mut Edit, id: &str, name: &str) -> Result<()> {
    let name = clean(name)?;
    Ok(e.update(Table::List, id, columns([("name", name.into())]))?)
}

pub fn set_color(e: &mut Edit, id: &str, color: &str) -> Result<()> {
    let color = color::clean(color)?;
    Ok(e.update(Table::List, id, columns([("color", color.into())]))?)
}

/// Sets how the list shows its items.
pub fn set_sort(e: &mut Edit, id: &str, sort: Sort) -> Result<()> {
    Ok(e.update(Table::List, id, columns([("sort", sort.by.name().into()), ("sort_desc", i64::from(sort.desc).into())]))?)
}

/// Puts a list at another place among the lists.
pub fn reorder(e: &mut Edit, id: &str, slot: Slot) -> Result<()> {
    reorder_row(e, Table::List, id, slot)
}

/// Deletes a list with its sections. One with items, done or not, is refused with their number, unless `with_content`
/// says that they go too. Returns how many rows of each table went besides the list itself.
pub fn delete(e: &mut Edit, id: &str, with_content: bool) -> Result<BTreeMap<Table, usize>> {
    let name = e.need(Table::List, id)?["name"].as_str().unwrap_or_default().to_string();
    // subtasks before their parents, which cannot go as long as something points at them
    let items: Vec<String> = e.rows(
        "WITH RECURSIVE tree(id, depth) AS (
             SELECT id, 0 FROM task WHERE list_id = ?1 AND parent_id IS NULL
             UNION ALL SELECT task.id, depth + 1 FROM task JOIN tree ON task.parent_id = tree.id)
         SELECT id FROM tree ORDER BY depth DESC",
        [id],
        |r| r.get(0),
    )?;
    if !items.is_empty() && !with_content {
        return Err(Refusal::NotEmpty { field: "id".into(), name, content: BTreeMap::from([(Table::Task, items.len())]) }.into());
    }
    let sections: Vec<String> = e.rows("SELECT id FROM section WHERE list_id = ?1", [id], |r| r.get(0))?;
    let content = [(Table::Task, &items), (Table::Section, &sections)];
    for (table, ids) in content {
        for id in ids {
            e.delete(table, id)?;
        }
    }
    e.delete(Table::List, id)?;
    Ok(content.into_iter().map(|(table, ids)| (table, ids.len())).filter(|(_, n)| *n > 0).collect())
}

fn clean(name: &str) -> Result<String> {
    Ok(clean_name(name, NAME_MAX).map_err(|fault| Refusal::name("name", fault))?)
}
