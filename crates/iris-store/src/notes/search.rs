//! Finding notes by words, or parts of words, in their title and text, and by a tag.

use super::listing::Note;
use crate::refusal::{Refusal, Result};
use crate::search::matching;
use crate::tags;
use crate::workspace::{Reader, Table};

/// The notes that contain every word of `query`, or parts of words, whatever the case and the accents. Notes with all
/// the words in the title come first, and among equals the one changed last. A word of one or two characters is only
/// found in titles.
pub fn search(r: &Reader, query: &str) -> Result<Vec<Note>> {
    let notes = Note::select(r, "ORDER BY modified_at DESC, position, id", [])?;
    matching(r, Table::Note, query, notes, |note| (&note.id, &note.title))
}

/// The notes that carry the tag called `tag`, the one changed last first.
pub fn tagged(r: &Reader, tag: &str) -> Result<Vec<Note>> {
    let tag = tags::find(r, tag)?.ok_or_else(|| Refusal::not_found("tag", tag))?;
    let carried = "WHERE id IN (SELECT note_id FROM note_tag WHERE tag_id = ?1) ORDER BY modified_at DESC, position, id";
    Note::select(r, carried, [tag.id])
}
