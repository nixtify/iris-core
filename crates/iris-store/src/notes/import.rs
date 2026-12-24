//! Bringing in the notes from before the workspace: rows of the `entries` table, which had only a text.

use super::folder;
use super::listing::Sort;
use crate::refusal::Result;
use crate::rows::columns;
use crate::text::repair_name;
use crate::workspace::{Edit, Reader, Table};
use iris_core::{Entry, EntryKind};

/// Where the workspace remembers the id of the inbox.
const INBOX: &str = "inbox";

/// A title made from a text is at most this long.
const TITLE_CUT: usize = 60;

/// The id of the folder for notes that nobody gave a place. It is known by its id, so it stays the same when the person
/// renames or moves it, or changes the language. When there is none (any more), the folder called `name` at the top level
/// becomes it, or a new one.
pub fn inbox(e: &mut Edit, name: &str) -> Result<String> {
    if let Some(id) = known_inbox(e)? {
        return Ok(id);
    }
    let id = match folder::child(e, None, name)? {
        Some(id) => id,
        None => folder::create(e, None, name, Sort::default())?,
    };
    e.set_meta(INBOX, &id)?;
    Ok(id)
}

/// The id of the inbox, when there is one.
pub fn known_inbox(r: &Reader) -> Result<Option<String>> {
    let id = r.meta(INBOX)?;
    Ok(match id {
        Some(id) if r.get(Table::Folder, &id)?.is_some() => Some(id),
        _ => None,
    })
}

/// A title for a text that has none: its first line with something in it, cut like a name that is too long.
pub fn title_of(text: &str) -> Option<String> {
    text.lines().find_map(|line| repair_name(line, TITLE_CUT))
}

/// Brings the notes among `entries` into the inbox (see [`inbox`]) in the order given, each under its old id with its
/// whole text and its time of creation. Ids that exist are left alone, so a second run adds nothing. `untitled` is the
/// title of a note without any text. Returns how many notes are new.
pub fn import(e: &mut Edit, entries: &[Entry], inbox_name: &str, untitled: &str) -> Result<usize> {
    let mut added = 0;
    for entry in entries.iter().filter(|entry| entry.kind == EntryKind::Note) {
        if e.get(Table::Note, &entry.id)?.is_some() {
            continue;
        }
        let folder = inbox(e, inbox_name)?;
        // rows from version 1 of the table have no time of creation
        let created = if entry.created_at > 0 { entry.created_at } else { e.now() };
        let title = title_of(&entry.title).unwrap_or_else(|| untitled.to_string());
        let row = columns([
            ("id", entry.id.as_str().into()),
            ("folder_id", folder.into()),
            ("title", title.into()),
            ("body", entry.title.as_str().into()),
            ("created_at", created.into()),
            ("modified_at", created.into()),
        ]);
        e.insert(Table::Note, row)?;
        added += 1;
    }
    Ok(added)
}
