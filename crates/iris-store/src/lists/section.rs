//! Sections of a list, for example one per shop.

use crate::refusal::{Refusal, Result};
use crate::rows::{columns, known, reorder_row};
use crate::text::{clean_name, fold_name};
use crate::workspace::{Edit, Reader, Slot, Table};
use rusqlite::Params;
use serde_json::Value;

const NAME_MAX: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub id: String,
    pub list_id: String,
    pub name: String,
}

impl Section {
    /// The sections that `rest` (joins and a condition) selects, in their manual order.
    fn select(r: &Reader, rest: &str, params: impl Params) -> Result<Vec<Self>> {
        let sql = format!("SELECT section.id, section.list_id, section.name FROM section {rest} ORDER BY section.position, section.id");
        Ok(r.rows(&sql, params, |r| Ok(Self { id: r.get(0)?, list_id: r.get(1)?, name: r.get(2)? }))?)
    }
}

/// The sections of a list, in the order a person gave them.
pub fn all(r: &Reader, list_id: &str) -> Result<Vec<Section>> {
    known(r, Table::List, list_id, "list_id")?;
    Section::select(r, "WHERE list_id = ?1", [list_id])
}

/// The section called `name` in a list, upper and lower case aside.
pub fn find(r: &Reader, list_id: &str, name: &str) -> Result<Option<Section>> {
    let name = fold_name(name.trim());
    Ok(all(r, list_id)?.into_iter().find(|section| fold_name(&section.name) == name))
}

/// Like [`find`], but a name the list does not have is refused. For moving an item: a section that was named and is not
/// there is a mistake, and nothing is added for it.
pub fn resolve(r: &Reader, list_id: &str, name: &str) -> Result<Section> {
    Ok(find(r, list_id, name)?.ok_or_else(|| Refusal::not_found("section", name))?)
}

/// The section an item says it is in.
pub(super) fn of_item(r: &Reader, item: &str) -> Result<Option<Section>> {
    Ok(Section::select(r, "JOIN task ON task.section_id = section.id WHERE task.id = ?1", [item])?.pop())
}

/// Adds a section behind the others of the list and returns its id.
pub fn create(e: &mut Edit, list_id: &str, name: &str) -> Result<String> {
    let name = clean(name)?;
    known(e, Table::List, list_id, "list_id")?;
    Ok(e.insert(Table::Section, columns([("list_id", list_id.into()), ("name", name.into())]))?)
}

pub fn rename(e: &mut Edit, id: &str, name: &str) -> Result<()> {
    let name = clean(name)?;
    Ok(e.update(Table::Section, id, columns([("name", name.into())]))?)
}

/// Puts a section at another place in its list.
pub fn reorder(e: &mut Edit, id: &str, slot: Slot) -> Result<()> {
    reorder_row(e, Table::Section, id, slot)
}

/// Deletes a section. Its items stay in the list, behind those that are above all sections, in the order they had.
/// Returns how many there were, without their subtasks.
pub fn delete(e: &mut Edit, id: &str) -> Result<usize> {
    e.need(Table::Section, id)?;
    let items: Vec<String> = e.rows("SELECT id FROM task WHERE section_id = ?1 ORDER BY position, id", [id], |r| r.get(0))?;
    for item in &items {
        e.update(Table::Task, item, columns([("section_id", Value::Null)]))?;
    }
    e.delete(Table::Section, id)?;
    Ok(items.len())
}

fn clean(name: &str) -> Result<String> {
    Ok(clean_name(name, NAME_MAX).map_err(|fault| Refusal::name("name", fault))?)
}
