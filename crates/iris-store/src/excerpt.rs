//! The place in a text where a search found something, as a line with the words marked.
//!
//! FTS5 has `snippet()` for this, which marks "Straße" for "strasse" as it should. But the words of one or two
//! characters are not in the index and it shows at most 64 groups of three, cut within words and pictures.

use crate::text::{cut_before, fold_search, is_space, joins};
use std::ops::Range;

/// A part of a line. Put together in their order the pieces are the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    /// Whether the search found this.
    pub hit: bool,
}

/// About as long as an excerpt gets, in characters. Only a longer word makes it longer, because it is shown whole.
const LENGTH: usize = 120;

/// How much of it stands before the word, when there is enough on both sides.
const BEFORE: usize = 40;

/// A word to look for, folded for a search.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sought<'a> {
    pub word: &'a str,
    /// It counts only where a word or a number begins.
    beginning: bool,
}

impl<'a> Sought<'a> {
    pub fn anywhere(word: &'a str) -> Self {
        Self { word, beginning: false }
    }

    pub fn beginning(word: &'a str) -> Self {
        Self { word, beginning: true }
    }

    pub fn is_in(self, text: &str) -> bool {
        first(text, self).is_some()
    }

    /// Its first place in a folded text, from `from` on.
    fn find(self, folded: &str, mut from: usize) -> Option<usize> {
        loop {
            let at = from + folded[from..].find(self.word)?;
            if !self.beginning || begins(folded, at) {
                return Some(at);
            }
            from = behind_first(folded, at);
        }
    }
}

/// Whether a word or a number begins at `at`: "kg" does in "2kg", "am" does not in "Kamera".
fn begins(folded: &str, at: usize) -> bool {
    let (before, first) = (folded[..at].chars().next_back(), folded[at..].chars().next());
    let within = |kind: fn(char) -> bool| before.is_some_and(kind) && first.is_some_and(kind);
    !within(char::is_alphabetic) && !within(char::is_numeric)
}

/// The place behind the character at `at`.
fn behind_first(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(1, char::len_utf8)
}

/// `line` in pieces.
pub(crate) fn marked(line: &str, words: &[Sought]) -> Vec<Piece> {
    let mut folded = Folded::new(line);
    folded.read(usize::MAX);
    let mut hits: Vec<Range<usize>> = words.iter().flat_map(|word| folded.all(*word)).collect();
    hits.sort_by_key(|hit| hit.start);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut end = 0;
    for hit in hits.into_iter().chain(std::iter::once(line.len()..line.len())) {
        if hit.start > end {
            pieces.push(Piece { text: line[end..hit.start].into(), hit: false });
            end = hit.start;
        }
        if hit.end > end {
            let more = &line[end..hit.end];
            match pieces.last_mut().filter(|last| last.hit) {
                Some(last) => last.text += more,
                None => pieces.push(Piece { text: more.into(), hit: true }),
            }
            end = hit.end;
        }
    }
    pieces
}

/// One line of `text` around the first place where `word` stands. It begins and ends between words where it can, with "…"
/// where something is left out.
pub(crate) fn excerpt(text: &str, word: Sought) -> Option<String> {
    let hit = first(text, word)?;
    // two for the "…"
    let room = LENGTH.saturating_sub(2 + text[hit.clone()].chars().count());
    let behind = text[hit.end..].chars().take(room).count();
    let start = back(text, hit.start, room - behind.min(room - BEFORE.min(room)));
    let before = text[start..hit.start].chars().count();
    let end = text[hit.end..].char_indices().nth(room - before).map_or(text.len(), |(at, _)| hit.end + at);

    let between_words = |at: usize| {
        let sides = [text[..at].chars().next_back(), text[at..].chars().next()];
        sides.iter().any(|side| side.is_none_or(breaks))
    };
    let start = match text[start..hit.start].find(breaks) {
        _ if between_words(start) => start,
        Some(space) => start + space,
        None => cut_before(text, start),
    };
    let end = match text[hit.end..end].rfind(breaks) {
        _ if between_words(end) => end,
        Some(space) => hit.end + space,
        None => cut_before(text, end),
    };
    let line = text[start..end].split(breaks).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    let more = |rest: &str| if rest.chars().all(breaks) { "" } else { "…" };
    Some(format!("{}{line}{}", more(&text[..start]), more(&text[end..])))
}

/// What becomes a space in a line. The words of a query are separated by the same characters, so none contains one.
fn breaks(c: char) -> bool {
    c.is_whitespace() || c.is_control()
}

/// The place `count` characters before `at`, or the beginning.
fn back(text: &str, at: usize, count: usize) -> usize {
    match count.checked_sub(1) {
        Some(n) => text[..at].char_indices().nth_back(n).map_or(0, |(at, _)| at),
        None => at,
    }
}

/// The first place of a word. The text is folded in steps and not much further than that, because it may be
/// a long one.
fn first(text: &str, sought: Sought) -> Option<Range<usize>> {
    let word = sought.word;
    let mut step = 256;
    let mut folded = Folded::new(text);
    let mut searched = 0;
    loop {
        folded.read(searched + word.len() + step);
        step = (2 * step).min(4096);
        if let Some(at) = sought.find(&folded.text, searched) {
            return Some(folded.origin(at, word.len()));
        }
        if folded.rest.is_empty() {
            return None;
        }
        // the word may have begun already
        searched = folded.text.len() - word.len();
        while !folded.text.is_char_boundary(searched) {
            searched -= 1;
        }
    }
}

/// A text as a search compares it, which knows where each part came from.
struct Folded<'a> {
    length: usize,
    /// What has not been read yet.
    rest: &'a str,
    text: String,
    /// Where each character with what belongs to it begins, in `text` and in the original.
    starts: Vec<(usize, usize)>,
}

impl<'a> Folded<'a> {
    fn new(original: &'a str) -> Self {
        Self { length: original.len(), rest: original, text: String::new(), starts: Vec::new() }
    }

    /// Reads on until `text` has `length` bytes, or to the end.
    fn read(&mut self, length: usize) {
        while self.text.len() < length {
            let mut chars = self.rest.chars();
            let Some(first) = chars.next() else { return };
            let space = breaks(first) || is_space(first);
            let mut last = first;
            let mut end = first.len_utf8();
            // nothing belongs to a space, or the word behind it could be lost with it
            for c in chars.take_while(|c| !space && !c.is_ascii()) {
                if !joins(last, c) {
                    break;
                }
                last = c;
                end += c.len_utf8();
            }
            let (part, rest) = self.rest.split_at(end);
            self.starts.push((self.text.len(), self.length - self.rest.len()));
            if space {
                self.text.push(' ');
            } else if first.is_ascii() && end == 1 {
                self.text.push(first.to_ascii_lowercase());
            } else {
                self.text += &fold_search(part);
            }
            self.rest = rest;
        }
    }

    /// Every place of a word, also where two of them overlap.
    fn all(&self, sought: Sought) -> Vec<Range<usize>> {
        let mut places = Vec::new();
        let mut from = 0;
        while let Some(at) = sought.find(&self.text, from) {
            places.push(self.origin(at, sought.word.len()));
            from = behind_first(&self.text, at);
        }
        places
    }

    /// Where a part of `text` came from. A character of which only a part is meant, such as "ß" for one "s", is whole.
    fn origin(&self, at: usize, length: usize) -> Range<usize> {
        let first = self.starts.partition_point(|(start, _)| *start <= at) - 1;
        let behind = self.starts.partition_point(|(start, _)| *start < at + length);
        let end = self.starts.get(behind).map_or(self.length - self.rest.len(), |(_, original)| *original);
        self.starts[first].1..end
    }
}

#[cfg(test)]
mod tests;
