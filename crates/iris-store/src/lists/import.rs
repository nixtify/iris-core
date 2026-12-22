//! Bringing in the lists from before the workspace: rows of the `entries` table, which named their list in each item.

use super::content::{Content, TITLE_MAX};
use super::list::{self, NAME_MAX};
use super::sort::Sort;
use crate::refusal::{Refusal, Result};
use crate::rows::columns;
use crate::text::{fold_name, repair_name};
use crate::workspace::{Edit, Table};
use iris_core::{Entry, EntryKind};
use std::collections::BTreeMap;

/// Brings the list items among `entries` into the workspace in the order given, each under its old id with its time of
/// creation; one that was done is done now, because the old rows do not say when. Ids that exist are left alone, so a
/// second run adds nothing. Returns how many items are new.
///
/// An item goes to the list of its name, which is added when there is none. Names that differ only in case are one list.
/// Two that become the same only because they are cut to the length a name may have stay two lists: the later one gets a
/// number. `unnamed` is the list of items that named none, `untitled` the title of an item without any text. Quantities
/// are not read out of the text.
pub fn import(e: &mut Edit, entries: &[Entry], unnamed: &str, untitled: &str) -> Result<usize> {
    // the folded old name of a list, and its id
    let mut lists: BTreeMap<String, String> = BTreeMap::new();
    let mut added = 0;
    for entry in entries.iter().filter(|entry| entry.kind == EntryKind::ListItem) {
        if e.get(Table::Task, &entry.id)?.is_some() {
            continue;
        }
        let old_name = fold_name(&entry.collection);
        let list_id = match lists.get(&old_name) {
            Some(id) => id.clone(),
            None => {
                let id = list_for(e, &entry.collection, unnamed, &lists)?;
                lists.insert(old_name, id.clone());
                id
            }
        };
        // rows from version 1 of the table have no time of creation
        let created = if entry.created_at > 0 { entry.created_at } else { e.now() };
        let mut row = content(&entry.title, untitled).columns()?;
        row.extend(columns([
            ("id", entry.id.as_str().into()),
            ("list_id", list_id.into()),
            ("completed_at", (!entry.pending).then(|| e.now()).into()),
            ("created_at", created.into()),
            ("modified_at", created.into()),
        ]));
        e.insert(Table::Task, row)?;
        added += 1;
    }
    Ok(added)
}

/// The list for an old name. One that another old name of this import has taken is not used again.
fn list_for(e: &mut Edit, old_name: &str, unnamed: &str, taken: &BTreeMap<String, String>) -> Result<String> {
    let name = repair_name(old_name, NAME_MAX).or_else(|| repair_name(unnamed, NAME_MAX)).ok_or_else(|| Refusal::invalid("unnamed"))?;
    let mut candidate = name.clone();
    let mut n = 1;
    loop {
        match list::find(e, &candidate)? {
            None => return list::create(e, &candidate, "", Sort::default()),
            Some(list) if !taken.values().any(|id| *id == list.id) => return Ok(list.id),
            Some(_) => {}
        }
        n += 1;
        let number = format!(" ({n})");
        candidate = repair_name(&name, NAME_MAX - number.len()).unwrap_or_default() + &number;
    }
}

/// An old text as an item. What does not fit into the title is kept in the description.
fn content(text: &str, untitled: &str) -> Content {
    let title = repair_name(text, TITLE_MAX).unwrap_or_else(|| untitled.to_string());
    let whole = fold_name(&title) == fold_name(text);
    Content { description: if whole { String::new() } else { text.to_string() }, ..Content::titled(&title) }
}
