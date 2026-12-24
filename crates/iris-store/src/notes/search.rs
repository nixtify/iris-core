//! Finding notes by words, or parts of words, in their title and text, and by a tag.

use super::folder;
use super::listing::Note;
use crate::refusal::{Refusal, Result};
use crate::search::{matching, show, Found, Hits};
use crate::tags;
use crate::workspace::{Reader, Table};

/// The notes that contain every word of `query`, or parts of words, whatever the case and the accents. Notes with all
/// the words in the title come first, and among equals the one changed last. A word of one or two characters is found in
/// a text where a word begins, and only beside a longer one; alone it is found in titles. When no note has it, it is left
/// out, which [`hits`] tells.
pub fn search(r: &Reader, query: &str) -> Result<Vec<Note>> {
    Ok(find(r, query, all(r)?)?.rows)
}

fn all(r: &Reader) -> Result<Vec<Note>> {
    Note::select(r, "ORDER BY modified_at DESC, position, id", [])
}

fn find(r: &Reader, query: &str, notes: Vec<Note>) -> Result<Found<Note>> {
    matching(r, Table::Note, query, notes, |note| (&note.id, &note.title), |note| text(r, note))
}

fn text(r: &Reader, note: &Note) -> Result<Vec<String>> {
    Ok(r.rows("SELECT body FROM note WHERE id = ?1", [&note.id], |r| r.get(0))?)
}

/// The first notes [`search`] finds, with their folders and the places of the words.
pub fn hits(r: &Reader, query: &str) -> Result<Hits<Note>> {
    hits_among(r, query, all(r)?)
}

/// The same among the notes that carry the tag called `tag`.
pub fn hits_tagged(r: &Reader, query: &str, tag: &str) -> Result<Hits<Note>> {
    hits_among(r, query, tagged(r, tag)?)
}

fn hits_among(r: &Reader, query: &str, notes: Vec<Note>) -> Result<Hits<Note>> {
    let path = |note: &Note| note.folder_id.as_deref().map_or(Ok(Vec::new()), |id| folder::names_to(r, id));
    show(query, find(r, query, notes)?, |note| &note.title, path, |note| text(r, note))
}

/// The notes that carry the tag called `tag`, the one changed last first.
pub fn tagged(r: &Reader, tag: &str) -> Result<Vec<Note>> {
    let tag = tags::find(r, tag)?.ok_or_else(|| Refusal::not_found("tag", tag))?;
    r.require_known(Table::Tag, Some(&tag.id))?;
    let carried = "WHERE id IN (SELECT note_id FROM note_tag WHERE tag_id = ?1) ORDER BY modified_at DESC, position, id";
    Note::select(r, carried, [tag.id])
}
