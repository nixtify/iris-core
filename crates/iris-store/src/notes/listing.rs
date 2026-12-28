//! What a folder holds, in the order it is shown.

use super::folder;
use super::preview::{preview, READ};
use crate::refusal::{Refusal, Result};
use crate::text::natural_key;
use crate::workspace::{Reader, Table};
use rusqlite::types::Type;
use rusqlite::{Params, Row};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortBy {
    /// The order a person gave by hand.
    #[default]
    Manual,
    Name,
    Created,
    Modified,
}

const SORTS: [(SortBy, &str); 4] =
    [(SortBy::Manual, "manual"), (SortBy::Name, "name"), (SortBy::Created, "created"), (SortBy::Modified, "modified")];

impl SortBy {
    /// Its name in the store and in the arguments of a tool.
    pub fn name(self) -> &'static str {
        SORTS.iter().find(|(by, _)| *by == self).map(|(_, name)| *name).expect("every order has a name")
    }

    pub fn from_name(name: &str) -> Option<Self> {
        SORTS.iter().find(|(_, n)| *n == name).map(|(by, _)| *by)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sort {
    pub by: SortBy,
    /// The other way around: Z to A, newest first, the manual order from behind.
    pub desc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub sort: Sort,
    pub created_at: i64,
    pub modified_at: i64,
}

/// A note without its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub folder_id: Option<String>,
    pub title: String,
    pub pinned: bool,
    /// The names of its tags, in the order of [`natural_key`].
    pub tags: Vec<String>,
    pub created_at: i64,
    pub modified_at: i64,
}

impl Folder {
    pub(super) fn need(r: &Reader, id: &str) -> Result<Self> {
        Ok(Self::select(r, "id = ?1", Some(id))?.pop().ok_or_else(|| Refusal::not_found("folder_id", id))?)
    }

    /// The folders for which `condition` holds, with `id` as `?1`.
    fn select(r: &Reader, condition: &str, id: Option<&str>) -> Result<Vec<Self>> {
        let sql = format!("SELECT id, parent_id, name, sort, sort_desc, created_at, modified_at FROM folder WHERE {condition}");
        Ok(r.rows(&sql, [id], Self::from_row)?)
    }

    fn from_row(r: &Row) -> rusqlite::Result<Self> {
        let by = SortBy::from_name(r.get_ref(3)?.as_str()?).ok_or(rusqlite::types::FromSqlError::InvalidType)?;
        let sort = Sort { by, desc: r.get(4)? };
        Ok(Self { id: r.get(0)?, parent_id: r.get(1)?, name: r.get(2)?, sort, created_at: r.get(5)?, modified_at: r.get(6)? })
    }
}

impl Note {
    /// The notes that `rest` (a condition and an order) selects, with `params` as `?1` and following.
    pub(super) fn select(r: &Reader, rest: &str, params: impl Params) -> Result<Vec<Self>> {
        let sql = format!(
            "SELECT id, folder_id, title, pinned, created_at, modified_at,
                (SELECT json_group_array(tag.name) FROM note_tag JOIN tag ON tag.id = note_tag.tag_id WHERE note_tag.note_id = note.id)
             FROM note {rest}"
        );
        let notes = r.rows(&sql, params, |r| {
            let mut tags: Vec<String> = serde_json::from_str(r.get_ref(6)?.as_str()?)
                .map_err(|e| rusqlite::Error::FromSqlConversionFailure(6, Type::Text, e.into()))?;
            tags.sort_by_cached_key(|name| natural_key(name));
            Ok(Self { id: r.get(0)?, folder_id: r.get(1)?, title: r.get(2)?, pinned: r.get(3)?, tags, created_at: r.get(4)?, modified_at: r.get(5)? })
        })?;
        Ok(notes)
    }
}

/// A folder as a line of the one it lies in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderLine {
    pub folder: Folder,
    /// How many notes it holds, those in the folders below it included.
    pub notes: usize,
}

/// A note as a line of its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteLine {
    pub note: Note,
    /// The first line of its text without the signs of Markdown, at most 160 characters. Empty when there is none.
    pub preview: String,
}

/// Folders stand before notes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Listing {
    pub folders: Vec<FolderLine>,
    pub notes: Vec<NoteLine>,
}

/// Every note with its whole text, whatever folder it is in, the one changed last first.
pub fn all(r: &Reader) -> Result<Vec<(Note, String)>> {
    let notes = Note::select(r, "ORDER BY modified_at DESC, position, id", [])?;
    let mut texts: BTreeMap<String, String> = r.rows("SELECT id, body FROM note", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    Ok(notes.into_iter().map(|note| (texts.remove(&note.id).unwrap_or_default(), note)).map(|(text, note)| (note, text)).collect())
}

/// One note with its whole text.
pub fn get(r: &Reader, id: &str) -> Result<(Note, String)> {
    let row = r.need(Table::Note, id)?;
    let note = Note::select(r, "WHERE id = ?1", [id])?.pop().ok_or_else(|| Refusal::not_found("id", id))?;
    Ok((note, row["body"].as_str().unwrap_or_default().to_string()))
}

/// How a folder is sorted.
pub fn sort_of(r: &Reader, folder: &str) -> Result<Sort> {
    Ok(Folder::need(r, folder)?.sort)
}

/// The folders and notes directly in `folder` as a screen shows them, in the order of [`names`].
pub fn contents(r: &Reader, folder: Option<&str>, top_level: Sort) -> Result<Listing> {
    let (folders, notes) = names(r, folder, top_level)?;
    let mut counts = folder::count_notes(r, folder)?;
    let start = format!("SELECT id, substr(body, 1, {READ}) FROM note WHERE folder_id IS ?1");
    let mut starts: BTreeMap<String, String> = r.rows(&start, [folder], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let folders = folders.into_iter().map(|folder| FolderLine { notes: counts.remove(&folder.id).unwrap_or_default(), folder });
    let notes = notes.into_iter().map(|note| {
        let start = starts.remove(&note.id).unwrap_or_default();
        NoteLine { preview: preview(&note.title, &start), note }
    });
    Ok(Listing { folders: folders.collect(), notes: notes.collect() })
}

/// The folders and notes directly in `folder`, sorted as the folder says and with pinned notes first. The top level
/// (`None`) has no row that could say it, so the caller gives its order. This looks into no text and no other folder.
pub fn names(r: &Reader, folder: Option<&str>, top_level: Sort) -> Result<(Vec<Folder>, Vec<Note>)> {
    r.require_known(Table::Folder, folder)?;
    let sort = folder.map_or(Ok(top_level), |id| sort_of(r, id))?;
    let mut folders = Folder::select(r, "parent_id IS ?1 ORDER BY position, id", folder)?;
    let mut notes = Note::select(r, "WHERE folder_id IS ?1 ORDER BY position, id", [folder])?;
    arrange(&mut folders, sort, |f| (&f.name, f.created_at, f.modified_at));
    arrange(&mut notes, sort, |n| (&n.title, n.created_at, n.modified_at));
    notes.sort_by_key(|n| !n.pinned);
    Ok((folders, notes))
}

/// Every folder with how many levels it lies below the top, each right before those in it, and neighbours in the order of
/// [`names`].
pub fn folders(r: &Reader, top_level: Sort) -> Result<Vec<(Folder, usize)>> {
    let mut within: BTreeMap<Option<String>, Vec<Folder>> = BTreeMap::new();
    for folder in Folder::select(r, "?1 IS NULL ORDER BY position, id", None)? {
        within.entry(folder.parent_id.clone()).or_default().push(folder);
    }
    let mut found = Vec::new();
    // the next one to be listed is the last
    let mut open: Vec<(Folder, usize)> = Vec::new();
    let mut inside = |open: &mut Vec<(Folder, usize)>, parent: Option<String>, sort: Sort, depth: usize| {
        let mut folders = within.remove(&parent).unwrap_or_default();
        arrange(&mut folders, sort, |f| (&f.name, f.created_at, f.modified_at));
        open.extend(folders.into_iter().rev().map(|folder| (folder, depth)));
    };
    inside(&mut open, None, top_level, 0);
    while let Some((folder, depth)) = open.pop() {
        inside(&mut open, Some(folder.id.clone()), folder.sort, depth + 1);
        found.push((folder, depth));
    }
    Ok(found)
}

/// Sorts `items`, which come in their manual order; that decides where `sort` finds no difference. `keys` gives an
/// item's name, creation and last change.
fn arrange<T>(items: &mut [T], sort: Sort, keys: impl Fn(&T) -> (&str, i64, i64)) {
    match sort.by {
        SortBy::Manual => {}
        SortBy::Name => items.sort_by_cached_key(|i| natural_key(keys(i).0)),
        SortBy::Created => items.sort_by_key(|i| keys(i).1),
        SortBy::Modified => items.sort_by_key(|i| keys(i).2),
    }
    if sort.desc {
        items.reverse();
    }
}
