//! Finding notes.

use super::listing::Note;
use crate::refusal::Result;
use crate::search::matching;
use crate::workspace::{Reader, Table};

/// The notes that contain every word of `query`, or parts of words, whatever the case and the accents. Notes with all
/// the words in the title come first, and among equals the one changed last. A word of one or two characters is only
/// found in titles.
pub fn search(r: &Reader, query: &str) -> Result<Vec<Note>> {
    let sql = format!("SELECT {} FROM note ORDER BY note.modified_at DESC, note.position, note.id", Note::COLUMNS);
    let notes = r.rows(&sql, [], Note::from_row)?;
    matching(r, Table::Note, query, notes, |note| (&note.id, &note.title))
}
