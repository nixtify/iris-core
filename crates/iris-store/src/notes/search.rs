//! Finding notes by words, or parts of words, in their title and text.

use super::listing::Note;
use crate::refusal::{Refusal, Result};
use crate::text::fold_search;
use crate::workspace::Reader;
use std::collections::BTreeSet;

/// The notes that contain every word of `query`, whatever the case and the accents. Notes with all the words in the
/// title come first, and among equals the one changed last. A word of one or two characters is only found in titles,
/// because the index of the texts holds groups of three.
pub fn search(r: &Reader, query: &str) -> Result<Vec<Note>> {
    let mut words = Vec::new();
    for word in query.split(|c: char| c.is_whitespace() || c.is_control()) {
        let folded = fold_search(word);
        if !folded.is_empty() {
            words.push((folded, indexed(r, word)?));
        }
    }
    if words.is_empty() {
        return Err(Refusal::invalid("query").into());
    }
    let sql = format!("SELECT {} FROM note ORDER BY note.modified_at DESC, note.position, note.id", Note::COLUMNS);
    let (mut by_title, mut by_text) = (Vec::new(), Vec::new());
    for note in r.rows(&sql, [], Note::from_row)? {
        let title = fold_search(&note.title);
        if words.iter().all(|(word, _)| title.contains(word)) {
            by_title.push(note);
        } else if words.iter().all(|(word, ids)| title.contains(word) || ids.contains(&note.id)) {
            by_text.push(note);
        }
    }
    by_title.append(&mut by_text);
    Ok(by_title)
}

/// The ids of the notes the index finds for a word, in title or text. The index keeps "ß" apart from "ss", which names
/// and titles do not, so it is asked for both.
fn indexed(r: &Reader, word: &str) -> Result<BTreeSet<String>> {
    let double = word.to_lowercase().replace('ß', "ss");
    let phrases = [double.replace("ss", "ß"), double].map(|spelling| format!("\"{}\"", spelling.replace('"', "\"\"")));
    let sql = "SELECT note.id FROM note_fts JOIN note ON note.doc = note_fts.rowid WHERE note_fts MATCH ?1";
    Ok(r.rows(sql, [phrases.join(" OR ")], |r| r.get(0))?.into_iter().collect())
}
