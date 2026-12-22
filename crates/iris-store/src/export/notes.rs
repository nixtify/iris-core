//! The tree of folders as directories, and each note as a file.

use super::fields::Fields;
use super::names;
use super::{File, Words, ABOUT};
use crate::refusal::Result;
use crate::text::natural_key;
use crate::workspace::Reader;
use std::collections::BTreeMap;

struct Folder {
    id: String,
    name: String,
    sort: String,
    sort_desc: bool,
    position: i64,
    created_at: i64,
    modified_at: i64,
}

struct Note {
    id: String,
    title: String,
    body: String,
    pinned: bool,
    position: i64,
    created_at: i64,
    modified_at: i64,
}

/// Rows by the id of the folder they are in, the oldest first.
type Within<T> = BTreeMap<Option<String>, Vec<T>>;

/// The files below `root`, the directory of the notes. Folders come before notes when two of them want one name.
pub(super) fn files(r: &Reader, root: &str, words: &Words) -> Result<Vec<File>> {
    let (mut folders, mut notes, mut tags) = (folders(r)?, notes(r)?, tags(r)?);
    let mut files = Vec::new();
    // not by calling itself, because folders may be nested to any depth
    let mut waiting = vec![(None, root.to_string())];
    while let Some((id, directory)) = waiting.pop() {
        let (folders, notes) = (folders.remove(&id).unwrap_or_default(), notes.remove(&id).unwrap_or_default());
        let wanted = folders.iter().map(|folder| (folder.name.as_str(), "")).chain(notes.iter().map(|note| (note.title.as_str(), ".md")));
        let mut paths = names::assign(wanted, words.untitled).into_iter().map(|name| format!("{directory}/{name}"));
        for (folder, path) in folders.into_iter().zip(paths.by_ref()) {
            files.push(File { path: format!("{path}/{ABOUT}"), content: folder.about() });
            waiting.push((Some(folder.id), path));
        }
        for (note, path) in notes.into_iter().zip(paths) {
            let tags = tags.remove(&note.id).unwrap_or_default();
            files.push(File { path, content: note.head(&tags) + &note.body });
        }
    }
    Ok(files)
}

impl Folder {
    fn about(&self) -> String {
        Fields::default()
            .text("id", &self.id)
            .text("name", &self.name)
            .text("sort", &self.sort)
            .flag("sort_desc", self.sort_desc)
            .number("position", self.position)
            .moment("created", self.created_at)
            .moment("modified", self.modified_at)
            .toml()
    }
}

impl Note {
    fn head(&self, tags: &[String]) -> String {
        Fields::default()
            .text("kind", "note")
            .text("id", &self.id)
            .text("title", &self.title)
            .texts("tags", tags)
            .flag("pinned", self.pinned)
            .number("position", self.position)
            .moment("created", self.created_at)
            .moment("modified", self.modified_at)
            .front_matter()
    }
}

fn folders(r: &Reader) -> Result<Within<Folder>> {
    let sql = "SELECT parent_id, id, name, sort, sort_desc, position, created_at, modified_at FROM folder ORDER BY created_at, id";
    let folder = |r: &rusqlite::Row| {
        let folder = Folder {
            id: r.get(1)?,
            name: r.get(2)?,
            sort: r.get(3)?,
            sort_desc: r.get(4)?,
            position: r.get(5)?,
            created_at: r.get(6)?,
            modified_at: r.get(7)?,
        };
        Ok((r.get(0)?, folder))
    };
    Ok(group(r.rows(sql, [], folder)?))
}

fn notes(r: &Reader) -> Result<Within<Note>> {
    let sql = "SELECT folder_id, id, title, body, pinned, position, created_at, modified_at FROM note ORDER BY created_at, id";
    let note = |r: &rusqlite::Row| {
        let note = Note {
            id: r.get(1)?,
            title: r.get(2)?,
            body: r.get(3)?,
            pinned: r.get(4)?,
            position: r.get(5)?,
            created_at: r.get(6)?,
            modified_at: r.get(7)?,
        };
        Ok((r.get(0)?, note))
    };
    Ok(group(r.rows(sql, [], note)?))
}

/// The names of the tags of every note that has some, sorted.
fn tags(r: &Reader) -> Result<BTreeMap<String, Vec<String>>> {
    let sql = "SELECT note_tag.note_id, tag.name FROM note_tag JOIN tag ON tag.id = note_tag.tag_id";
    let mut tags = group(r.rows(sql, [], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?);
    for names in tags.values_mut() {
        names.sort_by_cached_key(|name| natural_key(name));
    }
    Ok(tags)
}

fn group<K: Ord, T>(rows: Vec<(K, T)>) -> BTreeMap<K, Vec<T>> {
    let mut groups: BTreeMap<K, Vec<T>> = BTreeMap::new();
    for (key, row) in rows {
        groups.entry(key).or_default().push(row);
    }
    groups
}
