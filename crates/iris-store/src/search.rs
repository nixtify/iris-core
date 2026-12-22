//! Finding notes and items by words, or parts of words, in their title and text.

use crate::refusal::{Refusal, Result};
use crate::text::fold_search;
use crate::workspace::{Reader, Table};
use std::collections::BTreeSet;

/// Those of `rows` that contain every word of `query`, whatever the case and the accents. Rows with all the words in the
/// title come first; otherwise they keep their order. A word of one or two characters is only found in titles, because
/// the index of the texts holds groups of three. `keys` gives the id and the title of a row of `table`.
pub(crate) fn matching<T>(r: &Reader, table: Table, query: &str, rows: Vec<T>, keys: impl Fn(&T) -> (&str, &str)) -> Result<Vec<T>> {
    let mut words = Vec::new();
    for word in query.split(|c: char| c.is_whitespace() || c.is_control()) {
        let folded = fold_search(word);
        if !folded.is_empty() {
            words.push((folded, indexed(r, table, word)?));
        }
    }
    if words.is_empty() {
        return Err(Refusal::invalid("query").into());
    }
    let (mut by_title, mut by_text) = (Vec::new(), Vec::new());
    for row in rows {
        let (id, title) = keys(&row);
        let title = fold_search(title);
        if words.iter().all(|(word, _)| title.contains(word)) {
            by_title.push(row);
        } else if words.iter().all(|(word, ids)| title.contains(word) || ids.contains(id)) {
            by_text.push(row);
        }
    }
    by_title.append(&mut by_text);
    Ok(by_title)
}

/// The ids of the rows the index finds for a word, in title or text.
fn indexed(r: &Reader, table: Table, word: &str) -> Result<BTreeSet<String>> {
    let phrases: Vec<String> = spellings(word).iter().map(|spelling| format!("\"{}\"", spelling.replace('"', "\"\""))).collect();
    let name = table.name();
    let sql = format!("SELECT {name}.id FROM {name}_fts JOIN {name} ON {name}.doc = {name}_fts.rowid WHERE {name}_fts MATCH ?1");
    Ok(r.rows(&sql, [phrases.join(" OR ")], |r| r.get(0))?.into_iter().collect())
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
