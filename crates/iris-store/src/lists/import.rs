//! Bringing in the lists from before the workspace: rows of the `entries` table, which named their list in each item.

use super::content::{Content, TITLE_MAX};
use super::list::{self, NAME_MAX};
use super::sort::Sort;
use crate::refusal::{Refusal, Result};
use crate::rows::columns;
use crate::text::{fold_name, repair_name};
use crate::workspace::{Edit, Reader, Table};
use iris_core::{Entry, EntryKind};
use std::collections::BTreeMap;

/// Brings the list items among `entries` into the workspace in the order given, each under its old id with its time of
/// creation; one that was done is done now, because the old rows do not say when. Ids that exist are left alone, so a
/// second run adds nothing. Returns how many items are new.
///
/// An item goes to the list of its name, which is added when there is none. Names that differ only in case are one list.
/// Two that become the same only because they are cut to the length a name may have stay two lists: the later one gets a
/// number. As long as the rows of an earlier run are among `entries`, later ones go to the lists that run chose.
///
/// `unnamed` is the list of items that named none, `untitled` the title of an item without any text. Quantities are not
/// read out of the text.
pub fn import(e: &mut Edit, entries: &[Entry], unnamed: &str, untitled: &str) -> Result<usize> {
    // the folded old name of a list, and its id
    let mut lists = chosen(e, entries, unnamed)?;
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

/// The lists that an earlier run chose for the old names, seen from the items it brought. An item in a list that its old
/// name cannot have led to was moved since and does not count. Where the others differ, the list with most of them is
/// taken, and among equals the last one, because a list with a number stands behind the one without.
fn chosen(r: &Reader, entries: &[Entry], unnamed: &str) -> Result<BTreeMap<String, String>> {
    let lists = list::all(r)?;
    // for each old name the places in `lists`, and how many of its items are there
    let mut counts: BTreeMap<String, BTreeMap<usize, usize>> = BTreeMap::new();
    for entry in entries.iter().filter(|entry| entry.kind == EntryKind::ListItem) {
        let Some(row) = r.get(Table::Task, &entry.id)? else { continue };
        let at = lists.iter().position(|list| row["list_id"] == *list.id);
        if let Some(at) = at.filter(|at| comes_from(&lists[*at].name, &entry.collection, unnamed)) {
            *counts.entry(fold_name(&entry.collection)).or_default().entry(at).or_default() += 1;
        }
    }
    let most = |places: BTreeMap<usize, usize>| places.into_iter().max_by_key(|(_, items)| *items).map(|(at, _)| lists[at].id.clone());
    Ok(counts.into_iter().filter_map(|(old_name, places)| Some((old_name, most(places)?))).collect())
}

/// The list for an old name. One that another old name of this import has taken is not used again.
fn list_for(e: &mut Edit, old_name: &str, unnamed: &str, taken: &BTreeMap<String, String>) -> Result<String> {
    let name = new_name(old_name, unnamed).ok_or_else(|| Refusal::invalid("unnamed"))?;
    let mut n = 1;
    loop {
        let candidate = numbered(&name, n);
        match list::find(e, &candidate)? {
            None => return list::create(e, &candidate, "", Sort::default()),
            Some(list) if !taken.values().any(|id| *id == list.id) => return Ok(list.id),
            Some(_) => n += 1,
        }
    }
}

/// Whether [`list_for`] can have given `name` to the list of an old name, with a number or without.
fn comes_from(name: &str, old_name: &str, unnamed: &str) -> bool {
    let Some(first) = new_name(old_name, unnamed) else { return false };
    let number = name.strip_suffix(')').and_then(|name| name.rsplit_once(" (")).and_then(|(_, n)| n.parse().ok());
    [Some(1), number].into_iter().flatten().any(|n| fold_name(&numbered(&first, n)) == fold_name(name))
}

/// What a list with this old name is called now, before it gets a number.
fn new_name(old_name: &str, unnamed: &str) -> Option<String> {
    repair_name(old_name, NAME_MAX).or_else(|| repair_name(unnamed, NAME_MAX))
}

/// The name of the `n`th list that wants `name`: the first has it as it is.
fn numbered(name: &str, n: usize) -> String {
    if n == 1 {
        return name.to_string();
    }
    let number = format!(" ({n})");
    repair_name(name, NAME_MAX - number.len()).unwrap_or_default() + &number
}

/// An old text as an item. What does not fit into the title is kept in the description.
fn content(text: &str, untitled: &str) -> Content {
    let title = repair_name(text, TITLE_MAX).unwrap_or_else(|| untitled.to_string());
    let whole = fold_name(&title) == fold_name(text);
    Content { description: if whole { String::new() } else { text.to_string() }, ..Content::titled(&title) }
}
