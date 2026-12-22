//! Finding items, in all lists.

use super::item::Item;
use crate::refusal::Result;
use crate::search::matching;
use crate::workspace::{Reader, Table};

/// The items, done or not, that contain every word of `query`, or parts of words, whatever the case and the accents:
/// in the title, the description or the remark. Items with all the words in the title come first, and among equals the
/// one changed last. A word of one or two characters is only found in titles.
pub fn search(r: &Reader, query: &str) -> Result<Vec<Item>> {
    let items = Item::select(r, "ORDER BY modified_at DESC, position, id", [])?;
    matching(r, Table::Task, query, items, |item| (&item.id, &item.content.title))
}
