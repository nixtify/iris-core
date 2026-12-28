//! Finding items, in all lists.

use super::item::Item;
use crate::refusal::{Refusal, Result};
use crate::search::{matching, show, Found, Hits};
use crate::tags;
use crate::workspace::{Reader, Table};

/// The items, done or not, that contain every word of `query`, or parts of words, whatever the case and the accents:
/// in the title, the description or the remark. Items with all the words in the title come first, and among equals the
/// one changed last. A word of one or two characters is found as in the notes ([`crate::notes::search`]).
pub fn search(r: &Reader, query: &str) -> Result<Vec<Item>> {
    Ok(find(r, query, every(r)?)?.rows)
}

/// The first items [`search`] finds, with the name of their list and the places of the words.
pub fn hits(r: &Reader, query: &str) -> Result<Hits<Item>> {
    hits_among(r, query, every(r)?)
}

/// The same among the items that carry the tag called `tag`.
pub fn hits_tagged(r: &Reader, query: &str, tag: &str) -> Result<Hits<Item>> {
    hits_among(r, query, tagged(r, tag)?)
}

/// The items that carry the tag called `tag`, the one changed last first.
pub fn tagged(r: &Reader, tag: &str) -> Result<Vec<Item>> {
    let tag = tags::find(r, tag)?.ok_or_else(|| Refusal::not_found("tag", tag))?;
    r.require_known(Table::Tag, Some(&tag.id))?;
    Item::select(r, "WHERE id IN (SELECT task_id FROM task_tag WHERE tag_id = ?1) ORDER BY modified_at DESC, position, id", [tag.id])
}

fn every(r: &Reader) -> Result<Vec<Item>> {
    Item::select(r, "ORDER BY modified_at DESC, position, id", [])
}

fn hits_among(r: &Reader, query: &str, items: Vec<Item>) -> Result<Hits<Item>> {
    let path = |item: &Item| Ok(r.rows("SELECT name FROM list WHERE id = ?1", [&item.list_id], |r| r.get(0))?);
    show(query, find(r, query, items)?, |item| &item.content.title, path, texts)
}

fn find(r: &Reader, query: &str, items: Vec<Item>) -> Result<Found<Item>> {
    matching(r, Table::Task, query, items, |item| (&item.id, &item.content.title), texts)
}

fn texts(item: &Item) -> Result<Vec<String>> {
    Ok(vec![item.content.description.clone(), item.content.remark.clone()])
}
