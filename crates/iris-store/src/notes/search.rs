//! Finding notes by words, or parts of words, in their title and text, and by a tag.

use super::listing::Note;
use crate::refusal::{Refusal, Result};
use crate::tags;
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
    let (mut by_title, mut by_text) = (Vec::new(), Vec::new());
    for note in Note::select(r, "ORDER BY modified_at DESC, position, id", [])? {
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

/// The notes that carry the tag called `tag`, the one changed last first.
pub fn tagged(r: &Reader, tag: &str) -> Result<Vec<Note>> {
    let tag = tags::find(r, tag)?.ok_or_else(|| Refusal::not_found("tag", tag))?;
    let carried = "WHERE id IN (SELECT note_id FROM note_tag WHERE tag_id = ?1) ORDER BY modified_at DESC, position, id";
    Note::select(r, carried, [tag.id])
}

/// The ids of the notes the index finds for a word, in title or text.
fn indexed(r: &Reader, word: &str) -> Result<BTreeSet<String>> {
    let phrases: Vec<String> = spellings(word).iter().map(|spelling| format!("\"{}\"", spelling.replace('"', "\"\""))).collect();
    let sql = "SELECT note.id FROM note_fts JOIN note ON note.doc = note_fts.rowid WHERE note_fts MATCH ?1";
    Ok(r.rows(sql, [phrases.join(" OR ")], |r| r.get(0))?.into_iter().collect())
}

/// The index keeps "ß" apart from "ss", which names and titles do not. So it is asked for both at every place of the
/// word: "Wasserstraße" has one of each, and may be typed or written with two of the same.
fn spellings(word: &str) -> Vec<String> {
    /// Four places in every combination. Real words have fewer; behind that only "ss" is tried.
    const MOST: usize = 16;
    let typed = word.to_lowercase();
    let double = typed.replace('ß', "ss");
    let mut parts = double.split("ss");
    let mut all = vec![parts.next().unwrap_or_default().to_string()];
    for part in parts {
        let ways: &[&str] = if all.len() < MOST { &["ss", "ß"] } else { &["ss"] };
        all = all.iter().flat_map(|start| ways.iter().map(move |way| format!("{start}{way}{part}"))).collect();
    }
    if !all.contains(&typed) {
        all.push(typed);
    }
    all
}
