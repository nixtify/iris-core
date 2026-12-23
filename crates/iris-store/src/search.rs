//! Finding notes and items by words, or parts of words, in their title and text, and showing where they were found.

use crate::excerpt::{excerpt, marked, Piece};
use crate::refusal::{Refusal, Result};
use crate::text::{fold_search, is_invisible};
use crate::workspace::{Reader, Table};
use std::collections::BTreeSet;

/// Those of `rows` that contain every word of `query`, whatever the case and the accents. Rows with all the words in the
/// title come first; otherwise they keep their order. A word of one or two characters is only found in titles, because
/// the index of the texts holds groups of three. `keys` gives the id and the title of a row of `table`.
pub(crate) fn matching<T>(r: &Reader, table: Table, query: &str, rows: Vec<T>, keys: impl Fn(&T) -> (&str, &str)) -> Result<Vec<T>> {
    let words = words(query).map(|(word, folded)| Ok((folded, indexed(r, table, word)?))).collect::<Result<Vec<_>>>()?;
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

/// The words of a query as they were typed and as they are compared.
fn words(query: &str) -> impl Iterator<Item = (&str, String)> {
    query.split(|c: char| c.is_whitespace() || c.is_control()).map(|word| (word, fold_search(word))).filter(|(_, folded)| !folded.is_empty())
}

/// What a search found, to be shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Hits<T> {
    /// The first of them, at most 50.
    pub first: Vec<Hit<T>>,
    /// How many there are.
    pub total: usize,
}

/// One of them and where the words are in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit<T> {
    pub row: T,
    /// The names of what it lies in, from the top down.
    pub path: Vec<String>,
    pub title: Vec<Piece>,
    /// One line around the first word that is not in the title, about 120 characters. Empty when all of them are.
    pub found: Vec<Piece>,
}

/// How many hits are shown.
const SHOWN: usize = 50;

/// `rows`, which a search for `query` found, with the words marked. `title` gives the title of a row, `path` the names of
/// what it lies in, and `texts` what the search looks at besides the title; that is read only for a row that needs it.
pub(crate) fn show<T>(
    query: &str,
    rows: Vec<T>,
    title: impl Fn(&T) -> &str,
    path: impl Fn(&T) -> Result<Vec<String>>,
    texts: impl Fn(&T) -> Result<Vec<String>>,
) -> Result<Hits<T>> {
    let words: Vec<String> = words(query).map(|(_, folded)| folded).collect();
    // the index holds groups of three, so in a text nothing shorter was found
    let long: Vec<String> = words.iter().filter(|word| word.chars().count() >= 3).cloned().collect();
    let total = rows.len();
    let show = |row| {
        let folded = fold_search(title(&row));
        let found = match words.iter().find(|word| !folded.contains(*word)) {
            Some(word) => texts(&row)?.iter().find_map(|text| excerpt(text, word)).map(|line| marked(&line, &long)).unwrap_or_default(),
            None => Vec::new(),
        };
        Ok(Hit { path: path(&row)?, title: marked(title(&row), &words), found, row })
    };
    Ok(Hits { first: rows.into_iter().take(SHOWN).map(show).collect::<Result<_>>()?, total })
}

/// The ids of the rows the index finds for a word, in title or text.
fn indexed(r: &Reader, table: Table, word: &str) -> Result<BTreeSet<String>> {
    let name = table.name();
    let sql = format!("SELECT {name}.id FROM {name}_fts JOIN {name} ON {name}.doc = {name}_fts.rowid WHERE {name}_fts MATCH ?1");
    Ok(r.rows(&sql, [phrases(word)], |r| r.get(0))?.into_iter().collect())
}

/// A word as the index is asked for it: as text, in all its [`spellings`].
pub(crate) fn phrases(word: &str) -> String {
    spellings(word).iter().map(|spelling| format!("\"{}\"", spelling.replace('"', "\"\""))).collect::<Vec<_>>().join(" OR ")
}

/// The index has no invisible characters (`schema_v3.sql`), so none is asked for. It keeps "ß" apart from "ss", which
/// names and titles do not. So it is asked for both at every place of the
/// word: "Wasserstraße" has one of each, and may be typed or written with two of the same.
fn spellings(word: &str) -> Vec<String> {
    /// Four places in every combination. Real words have fewer; behind that only "ss" is tried.
    const MOST: usize = 16;
    let typed = word.chars().filter(|c| !is_invisible(*c)).collect::<String>().to_lowercase();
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
