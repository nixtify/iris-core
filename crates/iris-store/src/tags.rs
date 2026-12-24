//! Tags, which notes and the items of lists share, so that one tag can find both (`docs/adr/0009`, decisions 2 and 3).
//! Like the functions for notes and lists, these take an [`Edit`] or a [`Reader`] and begin no step of their own.
//!
//! A tag stays when nothing carries it any more: it has a colour, and the person may want it again.

use crate::color;
use crate::refusal::{Refusal, Result};
use crate::rows::{columns, known};
use crate::text::{clean_name, fold_name, natural_key};
use crate::workspace::{link, Edit, Reader, Table};
use rusqlite::Params;
use std::collections::{BTreeMap, BTreeSet};

const NAME_MAX: usize = 40;

/// What carries a tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Note,
    /// An item of a list.
    Task,
}

impl Owner {
    fn table(self) -> Table {
        match self {
            Owner::Note => Table::Note,
            Owner::Task => Table::Task,
        }
    }

    /// The table of the links, and its column for the owner.
    fn links(self) -> (Table, &'static str) {
        match self {
            Owner::Note => (Table::NoteTag, "note_id"),
            Owner::Task => (Table::TaskTag, "task_id"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub id: String,
    pub name: String,
    /// A key of the palette, or empty.
    pub color: String,
}

impl Tag {
    /// The tags that `rest` (joins and a condition) selects, by name.
    fn select(r: &Reader, rest: &str, params: impl Params) -> Result<Vec<Self>> {
        let sql = format!("SELECT tag.id, tag.name, tag.color FROM tag {rest}");
        let mut tags = r.rows(&sql, params, |r| Ok(Self { id: r.get(0)?, name: r.get(1)?, color: r.get(2)? }))?;
        tags.sort_by_cached_key(|tag| natural_key(&tag.name));
        Ok(tags)
    }
}

/// Every tag, by name.
pub fn all(r: &Reader) -> Result<Vec<Tag>> {
    Tag::select(r, "", [])
}

/// The tag called `name`, upper and lower case aside.
pub fn find(r: &Reader, name: &str) -> Result<Option<Tag>> {
    let name = fold_name(name.trim());
    Ok(all(r)?.into_iter().find(|tag| fold_name(&tag.name) == name))
}

/// A tag and how many carry it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    pub tag: Tag,
    pub notes: usize,
    /// Items of lists.
    pub tasks: usize,
}

/// Every tag with how many notes and items carry it, by name.
pub fn usage(r: &Reader) -> Result<Vec<Usage>> {
    let counts = |owner: Owner| -> Result<BTreeMap<String, usize>> {
        let sql = format!("SELECT tag_id, count(*) FROM {} GROUP BY tag_id", owner.links().0.name());
        Ok(r.rows(&sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
    };
    let (notes, tasks) = (counts(Owner::Note)?, counts(Owner::Task)?);
    let of = |counts: &BTreeMap<String, usize>, tag: &Tag| counts.get(&tag.id).copied().unwrap_or_default();
    Ok(all(r)?.into_iter().map(|tag| Usage { notes: of(&notes, &tag), tasks: of(&tasks, &tag), tag }).collect())
}

/// Every tag with how many of `notes` carry it, by name. A note that stands there twice counts once.
pub fn usage_among(r: &Reader, notes: &[String]) -> Result<Vec<(Tag, usize)>> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for note in BTreeSet::from_iter(notes) {
        for tag in of(r, Owner::Note, note)? {
            *counts.entry(tag.id).or_default() += 1;
        }
    }
    Ok(all(r)?.into_iter().map(|tag| (counts.remove(&tag.id).unwrap_or_default(), tag)).map(|(count, tag)| (tag, count)).collect())
}

/// Adds a tag and returns its id. A name that another tag has is refused; [`add`] takes the existing one.
pub fn create(e: &mut Edit, name: &str, color: &str) -> Result<String> {
    let name = clean(name, "name")?;
    let color = color::clean(color)?;
    insert(e, name, color)
}

pub fn rename(e: &mut Edit, id: &str, name: &str) -> Result<()> {
    let name = clean(name, "name")?;
    Ok(e.update(Table::Tag, id, columns([("name", name.into())]))?)
}

pub fn set_color(e: &mut Edit, id: &str, color: &str) -> Result<()> {
    let color = color::clean(color)?;
    Ok(e.update(Table::Tag, id, columns([("color", color.into())]))?)
}

/// Deletes a tag. The notes and items that carry it stay and lose it.
pub fn delete(e: &mut Edit, id: &str) -> Result<()> {
    Ok(e.delete(Table::Tag, id)?)
}

/// Gives everything that carries the tag `id` the tag `into` instead and deletes `id`: two spellings become one.
pub fn merge(e: &mut Edit, id: &str, into: &str) -> Result<()> {
    let into = known(e, Table::Tag, into, "into")?;
    let into = into["name"].as_str().unwrap_or_default();
    e.need(Table::Tag, id)?;
    if find(e, into)?.is_some_and(|tag| tag.id == id) {
        return Err(Refusal::invalid("into").into());
    }
    for owner in [Owner::Note, Owner::Task] {
        for holder in holders(e, owner, id)? {
            add(e, owner, &holder, into)?;
        }
    }
    delete(e, id)
}

/// The tags of a note or an item, by name.
pub fn of(r: &Reader, owner: Owner, id: &str) -> Result<Vec<Tag>> {
    r.need(owner.table(), id)?;
    let (links, column) = owner.links();
    Tag::select(r, &format!("JOIN {0} ON {0}.tag_id = tag.id WHERE {0}.{column} = ?1", links.name()), [id])
}

/// The ids of the notes or items that carry a tag, the one changed last first.
pub fn holders(r: &Reader, owner: Owner, tag_id: &str) -> Result<Vec<String>> {
    r.need(Table::Tag, tag_id)?;
    r.require_known(Table::Tag, Some(tag_id))?;
    let (table, (links, column)) = (owner.table().name(), owner.links());
    let sql = format!(
        "SELECT {table}.id FROM {table} JOIN {0} ON {0}.{column} = {table}.id WHERE {0}.tag_id = ?1
         ORDER BY {table}.modified_at DESC, {table}.id",
        links.name()
    );
    Ok(r.rows(&sql, [tag_id], |r| r.get(0))?)
}

/// Gives a note or an item the tag called `tag`, which is added when there is none. Returns the id of the tag. One that
/// is there already stays as it is.
pub fn add(e: &mut Edit, owner: Owner, id: &str, tag: &str) -> Result<String> {
    e.need(owner.table(), id)?;
    let name = clean(tag, "tag")?;
    let tag_id = match find(e, &name)? {
        Some(tag) => tag.id,
        None => insert(e, name, "")?,
    };
    let (links, column) = owner.links();
    if e.get(links, &link(id, &tag_id))?.is_none() {
        e.insert(links, columns([(column, id.into()), ("tag_id", tag_id.as_str().into())]))?;
    }
    Ok(tag_id)
}

/// Takes the tag called `tag` away from a note or an item. One that it does not carry is refused, so that nobody
/// reports a change that was none.
pub fn remove(e: &mut Edit, owner: Owner, id: &str, tag: &str) -> Result<()> {
    let name = fold_name(tag.trim());
    let carried = of(e, owner, id)?.into_iter().find(|t| fold_name(&t.name) == name);
    let carried = carried.ok_or_else(|| Refusal::not_found("tag", tag))?;
    Ok(e.delete(owner.links().0, &link(id, &carried.id))?)
}

fn insert(e: &mut Edit, name: String, color: &str) -> Result<String> {
    Ok(e.insert(Table::Tag, columns([("name", name.into()), ("color", color.into())]))?)
}

/// `field` is the parameter the name came in.
fn clean(name: &str, field: &str) -> Result<String> {
    Ok(clean_name(name, NAME_MAX).map_err(|fault| Refusal::name(field, fault))?)
}

#[cfg(test)]
mod tests;
