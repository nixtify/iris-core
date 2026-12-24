//! Finding items, in all lists.

use super::item::Item;
use crate::refusal::Result;
use crate::search::{matching, show, Found, Hits};
use crate::workspace::{Reader, Table};

/// The items, done or not, that contain every word of `query`, or parts of words, whatever the case and the accents:
/// in the title, the description or the remark. Items with all the words in the title come first, and among equals the
/// one changed last. A word of one or two characters is found as in the notes ([`crate::notes::search`]).
pub fn search(r: &Reader, query: &str) -> Result<Vec<Item>> {
    Ok(find(r, query)?.rows)
}

fn find(r: &Reader, query: &str) -> Result<Found<Item>> {
    let items = Item::select(r, "ORDER BY modified_at DESC, position, id", [])?;
    matching(r, Table::Task, query, items, |item| (&item.id, &item.content.title), texts)
}

fn texts(item: &Item) -> Result<Vec<String>> {
    Ok(vec![item.content.description.clone(), item.content.remark.clone()])
}

/// The first items [`search`] finds, with the name of their list and the places of the words.
pub fn hits(r: &Reader, query: &str) -> Result<Hits<Item>> {
    let path = |item: &Item| Ok(r.rows("SELECT name FROM list WHERE id = ?1", [&item.list_id], |r| r.get(0))?);
    show(query, find(r, query)?, |item| &item.content.title, path, texts)
}
