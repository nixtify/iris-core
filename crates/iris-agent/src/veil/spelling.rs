//! When two spellings are the same name. Two steps, because the second also makes ordinary words alike:
//!
//! - [`Spelling::Same`]: the case, the kind of apostrophe ("O'Neil", "O’Neil") and how an accent is stored (one
//!   character or two) do not count. Nobody would call these different spellings.
//! - [`Spelling::Similar`]: besides, "ß" is "ss" and "ä", "ö", "ü" are "ae", "oe", "ue". So "Gross" is the contact
//!   "Groß"; but "weiß" would be the contact "Weiss" as well.

use unicode_normalization::char::{decompose_canonical, is_combining_mark};

const DIAERESIS: char = '\u{308}';

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Spelling {
    Same,
    Similar,
}

/// A letter, a digit, or an accent on the letter before it.
pub(super) fn in_word(c: char) -> bool {
    c.is_alphanumeric() || is_combining_mark(c)
}

/// The first characters of `text` that make a word, as they are compared by [`Spelling::Similar`]; nothing when it
/// begins with something else.
pub(super) fn first_word(text: &str) -> String {
    let end = text.find(|c| !in_word(c)).unwrap_or(text.len());
    letters(&text[..end], Spelling::Similar).collect()
}

/// What of `text` is compared.
pub(super) fn letters(text: &str, spelling: Spelling) -> impl Iterator<Item = char> + '_ {
    let mut before = None;
    text.chars().flat_map(move |c| compared(c, spelling, &mut before))
}

/// Where `name`, given as its [`letters`], ends when `text` begins with it.
pub(super) fn end_of(name: &[char], text: &str) -> Option<usize> {
    let mut left = name.iter();
    let mut before = None;
    for (at, c) in text.char_indices() {
        if !compared(c, Spelling::Similar, &mut before).into_iter().all(|l| left.next() == Some(&l)) {
            return None;
        }
        if left.as_slice().is_empty() {
            return Some(at + c.len_utf8());
        }
    }
    None
}

/// What stands for `c` in a comparison. `before`: the letter before it, which the call moves on.
fn compared(c: char, spelling: Spelling, before: &mut Option<char>) -> Vec<char> {
    let similar = spelling == Spelling::Similar;
    let mut out = Vec::with_capacity(2);
    for small in c.to_lowercase() {
        decompose_canonical(small, |d| {
            let letter = match d {
                '’' | '‘' | 'ʼ' | '´' | '`' => '\'',
                DIAERESIS if similar && matches!(before, Some('a' | 'o' | 'u')) => 'e',
                'ß' if similar => {
                    out.push('s');
                    's'
                }
                d => d,
            };
            out.push(letter);
            *before = Some(letter);
        });
    }
    out
}
