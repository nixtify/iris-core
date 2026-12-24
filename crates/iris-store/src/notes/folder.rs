//! Folders: the tree notes lie in.

use super::listing::Sort;
use crate::refusal::{Refusal, Result};
use crate::rows::{columns, reorder_row};
use crate::text::{clean_name, fold_name};
use crate::workspace::{Edit, Reader, Slot, Table};
use std::collections::BTreeMap;

const NAME_MAX: usize = 80;

/// Adds a folder behind its siblings and returns its id. `parent` is `None` for the top level.
pub fn create(e: &mut Edit, parent: Option<&str>, name: &str, sort: Sort) -> Result<String> {
    let name = clean(name)?;
    let row = columns([
        ("parent_id", parent.into()),
        ("name", name.into()),
        ("sort", sort.by.name().into()),
        ("sort_desc", i64::from(sort.desc).into()),
    ]);
    Ok(e.insert(Table::Folder, row)?)
}

pub fn rename(e: &mut Edit, id: &str, name: &str) -> Result<()> {
    let name = clean(name)?;
    Ok(e.update(Table::Folder, id, columns([("name", name.into())]))?)
}

/// Moves a folder with all it holds into `parent`, behind what is there.
pub fn move_to(e: &mut Edit, id: &str, parent: Option<&str>) -> Result<()> {
    Ok(e.update(Table::Folder, id, columns([("parent_id", parent.into())]))?)
}

/// Sets how the folder lists its content.
pub fn set_sort(e: &mut Edit, id: &str, sort: Sort) -> Result<()> {
    Ok(e.update(Table::Folder, id, columns([("sort", sort.by.name().into()), ("sort_desc", i64::from(sort.desc).into())]))?)
}

/// Puts a folder at another place in the manual order of its siblings.
pub fn reorder(e: &mut Edit, id: &str, slot: Slot) -> Result<()> {
    reorder_row(e, Table::Folder, id, slot)
}

/// Deletes a folder. One that holds something is refused, with the number of folders and notes at any depth, unless
/// `with_content` says that they go too. Returns how many of each went besides the folder itself.
pub fn delete(e: &mut Edit, id: &str, with_content: bool) -> Result<BTreeMap<Table, usize>> {
    let content = empty(e, id, with_content)?;
    e.delete(Table::Folder, id)?;
    Ok(content)
}

/// Deletes what a folder holds, as [`delete`] does, and leaves the folder.
pub fn empty(e: &mut Edit, id: &str, with_content: bool) -> Result<BTreeMap<Table, usize>> {
    let name = e.need(Table::Folder, id)?["name"].as_str().unwrap_or_default().to_string();
    let folders = below(e, id)?;
    let notes: Vec<String> = e.rows(&format!("{BELOW} SELECT note.id FROM note JOIN below ON note.folder_id = below.id"), [id], |r| r.get(0))?;
    // the folder itself is among them
    let content: BTreeMap<Table, usize> =
        [(Table::Folder, folders.len() - 1), (Table::Note, notes.len())].into_iter().filter(|(_, n)| *n > 0).collect();
    if !content.is_empty() && !with_content {
        return Err(Refusal::NotEmpty { field: "id".into(), name, content }.into());
    }
    for note in &notes {
        e.delete(Table::Note, note)?;
    }
    for folder in folders.iter().skip(1).rev() {
        e.delete(Table::Folder, folder)?;
    }
    Ok(content)
}

/// No folder is deeper than there are folders. Without that limit a cycle, which an edit may hold until it ends, would
/// keep this going forever.
const BELOW: &str = "WITH RECURSIVE below(id, depth) AS (
    SELECT id, 0 FROM folder WHERE id = ?1
    UNION ALL SELECT folder.id, depth + 1 FROM folder JOIN below ON folder.parent_id = below.id
    WHERE depth < (SELECT count(*) FROM folder))";

/// The folder and every folder below it, a parent always before its children.
fn below(r: &Reader, id: &str) -> Result<Vec<String>> {
    Ok(r.rows(&format!("{BELOW} SELECT id FROM below ORDER BY depth"), [id], |r| r.get(0))?)
}

/// The id of the folder a path such as `Schule/Mathe` names, from the top level down. Names compare as they do among
/// siblings, so there is at most one. A missing part is named in the refusal.
pub fn resolve(r: &Reader, path: &str) -> Result<String> {
    let mut at: Option<String> = None;
    for name in parts(path) {
        at = Some(child(r, at.as_deref(), name)?.ok_or_else(|| Refusal::not_found("path", name))?);
    }
    Ok(at.ok_or_else(|| Refusal::invalid("path"))?)
}

/// The names a path consists of. No folder has a `/` in its name.
pub fn parts(path: &str) -> impl Iterator<Item = &str> {
    path.split('/').map(str::trim).filter(|name| !name.is_empty())
}

/// The path that [`resolve`] would take to this folder.
pub fn path_of(r: &Reader, id: &str) -> Result<String> {
    Ok(names_to(r, id)?.join("/"))
}

/// The names of the folders from the top level down to this one, its own included.
pub fn names_to(r: &Reader, id: &str) -> Result<Vec<String>> {
    Ok(way_to(r, id)?.into_iter().map(|(_, name)| name).collect())
}

/// The same with the id of each folder before its name.
pub fn way_to(r: &Reader, id: &str) -> Result<Vec<(String, String)>> {
    r.need(Table::Folder, id)?;
    let sql = "WITH RECURSIVE up(id, parent_id, name, height) AS (
            SELECT id, parent_id, name, 0 FROM folder WHERE id = ?1
            UNION ALL SELECT folder.id, folder.parent_id, folder.name, height + 1 FROM folder JOIN up ON folder.id = up.parent_id
            WHERE height < (SELECT count(*) FROM folder))
        SELECT id, name FROM up ORDER BY height DESC";
    Ok(r.rows(sql, [id], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

/// How many notes each folder directly in `parent` holds at any depth, by its id. Those without notes are left out.
pub(super) fn count_notes(r: &Reader, parent: Option<&str>) -> Result<BTreeMap<String, usize>> {
    // UNION leaves out what it has seen, so a cycle, which an edit may hold until it ends, comes to an end here
    let sql = "WITH RECURSIVE tree(top, id) AS (
            SELECT id, id FROM folder WHERE parent_id IS ?1
            UNION SELECT top, folder.id FROM folder JOIN tree ON folder.parent_id = tree.id)
        SELECT top, count(*) FROM tree JOIN note ON note.folder_id = tree.id GROUP BY top";
    Ok(r.rows(sql, [parent], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

/// The folder called `name` in `parent`.
pub fn child(r: &Reader, parent: Option<&str>, name: &str) -> Result<Option<String>> {
    let name = fold_name(name);
    let siblings = r.rows("SELECT id, name FROM folder WHERE parent_id IS ?1", [parent], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
    Ok(siblings.into_iter().find(|(_, sibling)| fold_name(sibling) == name).map(|(id, _)| id))
}

fn clean(name: &str) -> Result<String> {
    Ok(clean_name(name, NAME_MAX).map_err(|fault| Refusal::name("name", fault))?)
}
