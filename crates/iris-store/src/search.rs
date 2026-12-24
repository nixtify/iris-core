//! Finding notes and items by words, or parts of words, in their title and text, and showing where they were found.

pub use crate::excerpt::Piece;

use crate::excerpt::{excerpt, marked, Sought};
use crate::refusal::{Refusal, Result};
use crate::text::{fold_search, is_accent};
use crate::workspace::{Reader, Table};
use std::collections::BTreeSet;

/// The rows a search found.
pub(crate) struct Found<T> {
    pub rows: Vec<T>,
    left_out: Vec<String>,
}

/// Those of `rows` that contain every word of `query`, whatever the case and the accents. Rows with all the words in the
/// title come first; otherwise they keep their order. `keys` gives the id and the title of a row of `table`, `texts` what
/// the search looks at besides the title.
///
/// The index of the texts holds groups of three characters, so for a short word the texts themselves are read. Therefore
/// a longer word has to narrow the rows down first; a query of short words alone looks at titles only. And a short word
/// counts in a text only where a word or a number begins, because "am" is somewhere in nearly every text. When no row has
/// the short words as well, they are left out, and the result says so.
///
/// "aß" is a longer word, because it is also written "ass", but the index knows only that spelling. So beside a word it
/// knows for certain, the texts are read for the other one.
pub(crate) fn matching<T>(
    r: &Reader,
    table: Table,
    query: &str,
    rows: Vec<T>,
    keys: impl Fn(&T) -> (&str, &str),
    texts: impl Fn(&T) -> Result<Vec<String>>,
) -> Result<Found<T>> {
    let (short, long): (Vec<_>, Vec<_>) = words(query).partition(|(word, _)| is_short(word));
    if short.is_empty() && long.is_empty() {
        return Err(Refusal::invalid("query").into());
    }
    let long = long.into_iter().map(|(word, folded)| Long::look_up(r, table, word, folded)).collect::<Result<Vec<_>>>()?;
    let narrowed = long.iter().any(|word| !word.partly);
    let (mut with_all, mut without_short) = (Ranked::default(), Ranked::default());
    for row in rows {
        let (id, title) = keys(&row);
        let title = fold_search(title);
        let unknown: Vec<&Long> = long.iter().filter(|word| !title.contains(&word.folded) && !word.ids.contains(id)).collect();
        if unknown.iter().any(|word| !word.partly || !narrowed) {
            continue;
        }
        let long_in_title = long.iter().all(|word| title.contains(&word.folded));
        let missing: Vec<Sought> = short.iter().filter(|(_, word)| !title.contains(word)).map(|(_, word)| Sought::beginning(word)).collect();
        let reads = !unknown.is_empty() || !missing.is_empty() && !long.is_empty();
        let texts = if reads { texts(&row)? } else { Vec::new() };
        let has = |word: Sought| texts.iter().any(|text| word.is_in(text));
        if !unknown.iter().all(|word| has(Sought::anywhere(&word.folded))) {
            continue;
        }
        if missing.is_empty() {
            with_all.add(row, long_in_title);
        } else if !long.is_empty() {
            if missing.into_iter().all(has) { with_all.add(row, false) } else { without_short.add(row, long_in_title) }
        }
    }
    let rows = with_all.rows();
    if !rows.is_empty() || without_short.is_empty() {
        return Ok(Found { rows, left_out: Vec::new() });
    }
    Ok(Found { rows: without_short.rows(), left_out: short.into_iter().map(|(word, _)| word.to_string()).collect() })
}

/// A word the index is asked for.
struct Long {
    folded: String,
    /// The rows the index has it in.
    ids: BTreeSet<String>,
    /// One of its spellings is too short for the index.
    partly: bool,
}

impl Long {
    fn look_up(r: &Reader, table: Table, word: &str, folded: String) -> Result<Self> {
        Ok(Self { folded, ids: indexed(r, table, word)?, partly: spellings(word).iter().any(|spelling| is_too_short(spelling)) })
    }
}

/// Rows that have the words in the title, and those that have some of them only in the text.
struct Ranked<T>(Vec<T>, Vec<T>);

impl<T> Default for Ranked<T> {
    fn default() -> Self {
        Self(Vec::new(), Vec::new())
    }
}

impl<T> Ranked<T> {
    fn add(&mut self, row: T, by_title: bool) {
        if by_title { &mut self.0 } else { &mut self.1 }.push(row);
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty() && self.1.is_empty()
    }

    fn rows(mut self) -> Vec<T> {
        self.0.append(&mut self.1);
        self.0
    }
}

/// Whether the index does not know the word, because no spelling of it has three characters.
fn is_short(word: &str) -> bool {
    spellings(word).iter().all(|spelling| is_too_short(spelling))
}

/// An accent is no character of its own in the index, however it is typed.
fn is_too_short(spelling: &str) -> bool {
    spelling.chars().filter(|c| !is_accent(*c)).count() < 3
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
    /// The words of one or two characters, as they were typed, when nothing has them besides the longer ones: these rows
    /// were found without them, which whoever shows them has to say.
    pub left_out: Vec<String>,
}

/// One of them and where the words are in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit<T> {
    pub row: T,
    /// The names of what it lies in, from the top down.
    pub path: Vec<String>,
    pub title: Vec<Piece>,
    /// One line around the first word that is not in the title, a longer one before a short one, about 120 characters. Empty when all of them are.
    pub found: Vec<Piece>,
}

/// How many hits are shown.
const SHOWN: usize = 50;

/// What a search for `query` found, with the words marked. `title` gives the title of a row, `path` the names of what it
/// lies in, and `texts` what the search looks at besides the title; that is read only for a row that needs it.
pub(crate) fn show<T>(
    query: &str,
    found: Found<T>,
    title: impl Fn(&T) -> &str,
    path: impl Fn(&T) -> Result<Vec<String>>,
    texts: impl Fn(&T) -> Result<Vec<String>>,
) -> Result<Hits<T>> {
    let Found { rows, left_out } = found;
    let (short, long): (Vec<_>, Vec<_>) = words(query).partition(|(word, _)| is_short(word));
    let short = if left_out.is_empty() { short } else { Vec::new() };
    // the longer words come first: a line around the first "am" says little
    let in_text: Vec<Sought> = long.iter().map(|(_, word)| Sought::anywhere(word)).chain(short.iter().map(|(_, word)| Sought::beginning(word))).collect();
    let in_title: Vec<Sought> = long.iter().chain(&short).map(|(_, word)| Sought::anywhere(word)).collect();
    let total = rows.len();
    let show = |row| {
        let folded = fold_search(title(&row));
        let found = match in_text.iter().find(|sought| !folded.contains(sought.word)) {
            Some(sought) => texts(&row)?.iter().find_map(|text| excerpt(text, *sought)).map(|line| marked(&line, &in_text)).unwrap_or_default(),
            None => Vec::new(),
        };
        Ok(Hit { path: path(&row)?, title: marked(title(&row), &in_title), found, row })
    };
    Ok(Hits { first: rows.into_iter().take(SHOWN).map(show).collect::<Result<_>>()?, total, left_out })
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

/// The characters an index leaves out of a text (`workspace/schema_v3.sql`, `history/schema_v1.sql`). It is asked without them, and only them: others that
/// nobody sees, such as the one in "❤\u{fe0f}", are in the index.
const HIDDEN: [char; 8] = ['\u{ad}', '\u{200b}', '\u{200c}', '\u{200d}', '\u{200e}', '\u{200f}', '\u{2060}', '\u{feff}'];

/// The index keeps "ß" apart from "ss", which names and titles do not. So it is asked for both at every place of the
/// word: "Wasserstraße" has one of each, and may be typed or written with two of the same.
fn spellings(word: &str) -> Vec<String> {
    /// Four places in every combination. Real words have fewer; behind that only "ss" is tried.
    const MOST: usize = 16;
    let typed = word.replace(HIDDEN, "").to_lowercase();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Each text the index gets loses exactly the characters a query loses.
    #[test]
    fn the_index_leaves_out_what_a_query_does() {
        let schemas = concat!(include_str!("workspace/schema_v3.sql"), include_str!("history/schema_v1.sql"));
        let texts: Vec<&str> = schemas.lines().filter(|line| line.trim_start().starts_with("replace(")).collect();
        // two of a note, three of an item, one of a message
        assert_eq!(texts.len(), 6);
        for text in texts {
            let left_out = text.split("char(0x").skip(1).map(|rest| u32::from_str_radix(rest.split(')').next().unwrap(), 16).unwrap());
            assert!(left_out.eq(HIDDEN.map(u32::from)), "{text}");
        }
    }
}
