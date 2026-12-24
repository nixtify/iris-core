//! Names and titles as text: cleaning them, comparing them, folding them for a search, and their natural order; and how
//! lines end.
//! Folders, lists, sections and tags share these rules, so a name means the same everywhere.

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// Why a name cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NameFault {
    /// Nothing in it, or nothing one could see.
    #[error("the name is empty")]
    Empty,
    #[error("the name is longer than {max} characters")]
    TooLong { max: usize },
    /// A line break, a tab, a NUL or the like.
    #[error("the name contains a control character")]
    ControlCharacter,
    /// A character that turns the direction of the text after it around, so that it reads as something it is not.
    #[error("the name contains a character that reverses text")]
    ReversesText,
}

/// A name or title as it is stored: Unicode form NFC, no white space at the ends, 1 to `max` characters and at least
/// one that can be seen. Control characters are refused and not dropped, also at the ends: whoever sends one means
/// something else than a name.
pub fn clean_name(raw: &str, max: usize) -> Result<String, NameFault> {
    if raw.contains(breaks_line) {
        return Err(NameFault::ControlCharacter);
    }
    if raw.contains(reverses_text) {
        return Err(NameFault::ReversesText);
    }
    let name: String = raw.trim().nfc().collect();
    match name.chars().count() {
        _ if name.chars().all(is_blank) => Err(NameFault::Empty),
        n if n > max => Err(NameFault::TooLong { max }),
        _ => Ok(name),
    }
}

/// Like [`clean_name`], but for old data, which must not get lost over its name: control characters become spaces,
/// those that reverse text go, and a long name ends after the last word that fits, unless that would cost more than half
/// of it. `None` when nothing is left.
pub fn repair_name(raw: &str, max: usize) -> Option<String> {
    if let Ok(name) = clean_name(raw, max) {
        return Some(name);
    }
    let kept = raw.chars().filter(|c| !reverses_text(*c)).map(|c| if breaks_line(c) { ' ' } else { c });
    let words = kept.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let end = match words.char_indices().nth(max) {
        None => words.len(),
        Some((limit, ' ')) => limit,
        Some((limit, _)) => words[..limit].rfind(' ').filter(|end| end * 2 >= limit).unwrap_or(limit),
    };
    Some(words[..end].to_string()).filter(|name| !name.chars().all(is_blank))
}

/// Control characters, and the two line breaks Unicode does not count among them.
pub(crate) fn breaks_line(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

pub(crate) fn reverses_text(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Nothing to see. Next to other characters these are fine, but a name of nothing else looks empty.
pub(crate) fn is_blank(c: char) -> bool {
    is_space(c) || is_invisible(c)
}

/// White space, and the characters that look like it.
pub(crate) fn is_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{2800}' | '\u{3164}' | '\u{ffa0}')
}

/// Characters without a picture of their own: Unicode's Default_Ignorable_Code_Point, without the two that take up room.
/// An emoji of a family is held together by one of them, and some flags are written with others.
pub(crate) fn is_invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180f}'
        | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
        | '\u{fff0}'..='\u{fff8}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// Whether `c` is drawn as one picture with the character before it: an accent, a skin tone, the rest of a family.
pub(crate) fn joins(before: char, c: char) -> bool {
    is_invisible(c) || is_combining_mark(c) || matches!(c, '\u{1f3fb}'..='\u{1f3ff}') || (before == '\u{200d}' && !is_space(c))
}

/// The last place up to `at` where `text` can be cut without taking a picture apart, flags included.
pub(crate) fn cut_before(text: &str, at: usize) -> usize {
    let is_flag = |c: char| matches!(c, '\u{1f1e6}'..='\u{1f1ff}');
    let mut end = at;
    while let (Some(before), Some(c)) = (text[..end].chars().next_back(), text[end..].chars().next()) {
        // two letters make a flag, so an odd number of them before the cut leaves half of one
        let halves_flag = is_flag(c) && text[..end].chars().rev().take_while(|c| is_flag(*c)).count() % 2 == 1;
        if !joins(before, c) && !halves_flag {
            return end;
        }
        end -= before.len_utf8();
    }
    // nothing but one endless picture: better a part of it than nothing
    if end == 0 { at } else { end }
}

/// The text with `\n` at the end of its lines. A note keeps the `\r\n` it came with until its text changes; from then on
/// it has one form, and a passage fits whichever of the two it was sent with.
pub(crate) fn unix(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// Two names are the same when their folded forms are. What does not count: the case ("Straße" and "STRASSE"), how an
/// accent is encoded, invisible characters, and which and how much white space there is. The accent itself does count:
/// "Cafe" and "Café" are two names.
pub fn fold_name(name: &str) -> String {
    fold(name, |_| true)
}

/// The form in which a search compares: like [`fold_name`], and without accents, so "kase" finds "Käse".
pub fn fold_search(text: &str) -> String {
    fold(text, |c| !is_accent(c))
}

/// An accent as a character of its own, behind the letter it belongs to.
pub(crate) fn is_accent(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// `counts` says which characters of the decomposed text stay.
fn fold(text: &str, counts: impl Fn(char) -> bool) -> String {
    let seen = text.chars().filter(|c| !is_invisible(*c));
    let folded = fold_case(seen.nfd().filter(|c| counts(*c)));
    folded.split(is_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Unicode's full case folding. The way over upper case is what makes "ß" the same as "ss" and "ς" the same as "σ".
fn fold_case(decomposed: impl Iterator<Item = char>) -> String {
    let mut folded = String::new();
    for c in decomposed {
        match c {
            // a letter of its own in Turkish, although its upper case is the common "I"
            'ı' => folded.push(c),
            _ => folded.extend(c.to_lowercase().flat_map(char::to_uppercase).flat_map(char::to_lowercase)),
        }
    }
    folded.nfc().collect()
}

/// A key to sort names by. Numbers count as numbers ("Notiz 2" before "Notiz 10"), and accents and case decide only
/// between names that are otherwise equal, so "Äpfel" stands next to "Apfel" and not behind "Zucker". No collation of
/// a particular language.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NaturalKey {
    parts: Vec<Part>,
    name: String,
}

/// One character, or a whole number as `'0'`, its count of digits and the digits. That way numbers stand where digits
/// stand among the other characters, and a number may be of any length.
type Part = (char, usize, String);

pub fn natural_key(name: &str) -> NaturalKey {
    let text = fold_search(name);
    let mut parts = Vec::new();
    let mut rest = text.as_str();
    while let Some(first) = rest.chars().next() {
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if end == 0 {
            parts.push((first, 0, String::new()));
            rest = &rest[first.len_utf8()..];
        } else {
            let digits = rest[..end].trim_start_matches('0');
            parts.push(('0', digits.len(), digits.to_string()));
            rest = &rest[end..];
        }
    }
    NaturalKey { parts, name: name.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "é" as one character and as "e" with a combining accent.
    const COMPOSED: &str = "Caf\u{e9}";
    const DECOMPOSED: &str = "Cafe\u{301}";

    #[test]
    fn a_clean_name_is_composed_and_trimmed() {
        assert_eq!(clean_name(" \u{a0}Einkauf\u{3000} ", 80).unwrap(), "Einkauf");
        assert_eq!(clean_name(DECOMPOSED, 80).unwrap(), COMPOSED);
        // everything a person may type stays, white space inside included
        for name in ["Was? Wann", "Schule/Mathe", "Rock  &  Pop", "👨‍👩‍👧 Familie", "买东西"] {
            assert_eq!(clean_name(name, 80).unwrap(), name);
        }
    }

    #[test]
    fn a_name_has_a_length() {
        assert_eq!(clean_name(&"ü".repeat(80), 80).unwrap().chars().count(), 80);
        assert_eq!(clean_name(&"ü".repeat(81), 80), Err(NameFault::TooLong { max: 80 }));
        // counted as stored: without the spaces around it, and an accent is no character of its own
        assert_eq!(clean_name(&format!("  {}  ", "e\u{301}".repeat(80)), 80).unwrap(), "é".repeat(80));
        for nothing in ["", "   ", "\u{a0}", "\u{200b}", "\u{2060}\u{feff}", " \u{ad} ", "\u{3164}", "\u{2800} \u{2800}", "\u{200d}\u{fe0f}"] {
            assert_eq!(clean_name(nothing, 80), Err(NameFault::Empty));
        }
    }

    /// Alone they are nothing to see, however many there are. Next to something they stay in the name.
    #[test]
    fn invisible_characters_make_no_name() {
        let invisible: Vec<char> = ('\0'..=char::MAX).filter(|c| is_invisible(*c) && !reverses_text(*c)).collect();
        // Unicode 17 lists 4174: without the 9 that reverse text and the 2 that look like a space
        assert_eq!(invisible.len(), 4163);
        for c in &invisible {
            assert_eq!(clean_name(&c.to_string(), 80), Err(NameFault::Empty), "{c:?}");
        }
        let hidden: String = "Hinweis".chars().map(|c| char::from_u32(0xe0000 + c as u32).unwrap()).collect();
        assert_eq!(clean_name(&hidden.repeat(20), 80), Err(NameFault::Empty));
        let scotland = "🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}";
        assert_eq!(clean_name(scotland, 80).unwrap(), scotland);
    }

    #[test]
    fn a_name_with_a_control_character_is_refused() {
        for bad in ["a\0b", "a\nb", "a\tb", "a\r\n", "\nEinkauf", "a\u{7f}", "a\u{85}b", "a\u{2028}b", "a\u{2029}", "\0"] {
            assert_eq!(clean_name(bad, 80), Err(NameFault::ControlCharacter), "{bad:?}");
        }
    }

    #[test]
    fn a_name_that_reverses_text_is_refused() {
        for c in ('\u{202a}'..='\u{202e}').chain('\u{2066}'..='\u{2069}') {
            assert_eq!(clean_name(&format!("Rechnung{c}gpj"), 80), Err(NameFault::ReversesText), "{c:?}");
            assert_eq!(repair_name(&format!("Rechnung{c}gpj"), 80).unwrap(), "Rechnunggpj");
        }
        // Hebrew and Arabic need none of them
        assert_eq!(clean_name("קניות 2", 80).unwrap(), "קניות 2");
    }

    #[test]
    fn repairing_leaves_a_good_name_alone() {
        for name in [" Rock  &  Pop ", DECOMPOSED, "Schule/Mathe"] {
            assert_eq!(repair_name(name, 80), clean_name(name, 80).ok());
        }
    }

    #[test]
    fn repairing_keeps_what_it_can() {
        let repaired = |raw: &str, max| repair_name(raw, max).unwrap();
        assert_eq!(repaired("\tEinkauf\r\nSamstag\0", 80), "Einkauf Samstag");
        // the last word that fits, whether the limit falls into a word, behind it or behind the space
        assert_eq!(repaired("Brot und Käse", 7), "Brot");
        assert_eq!(repaired("Brot und Käse", 8), "Brot und");
        assert_eq!(repaired("Brot und Käse", 9), "Brot und");
        assert_eq!(repaired("Brot und Käse", 13), "Brot und Käse");
        // no word that fits, or only so short a one that most of the room would be wasted
        assert_eq!(repaired(&"ü".repeat(100), 80), "ü".repeat(80));
        assert_eq!(repaired("Rezept: https://example.org/kartoffelsuppe", 30), "Rezept: https://example.org/ka");
        assert_eq!(repaired(&format!("\u{feff} {}", "a".repeat(81)), 80), format!("\u{feff} {}", "a".repeat(78)));
        for nothing in ["", " \n ", "\0", "\u{200b}\n", "\u{202e}"] {
            assert_eq!(repair_name(nothing, 80), None);
        }
    }

    #[test]
    fn a_repaired_name_is_clean() {
        for raw in ["a\0b", "\n\nx ", "e\u{301}\t", "ein sehr langer Name", "Donaudampfschiff", "a\u{2028} \u{301}b", "e\u{202e}\u{301}"] {
            for max in 1..20 {
                let name = repair_name(raw, max).unwrap();
                assert_eq!(clean_name(&name, max).as_ref(), Ok(&name), "{raw:?} {max}");
            }
        }
    }

    #[test]
    fn a_cut_leaves_pictures_whole() {
        // a family, a skin tone, an accent, a sign with a variant, a flag of two letters and one of tags
        for picture in ["👨\u{200d}👩\u{200d}👧", "👍\u{1f3fd}", "e\u{301}", "❤\u{fe0f}", "🇩🇪", "🏴\u{e0067}\u{e007f}"] {
            let text = format!("ab{picture}{picture}c");
            let whole = [0, 1, 2, 2 + picture.len(), 2 + 2 * picture.len(), text.len()];
            for (at, _) in text.char_indices() {
                assert_eq!(cut_before(&text, at), *whole.iter().rfind(|end| **end <= at).unwrap(), "{text} {at}");
            }
        }
        // one that never ends
        assert_eq!(cut_before(&format!("a{}", "\u{301}".repeat(9)), 5), 5);
    }

    #[test]
    fn names_are_the_same_whatever_the_case_and_the_encoding() {
        for (a, b) in [("Straße", "STRASSE"), ("STRAẞE", "strasse"), ("Übung", "ÜBUNG"), (COMPOSED, DECOMPOSED), ("ΟΔΟΣ", "οδος"), ("ΟΔΟΣ", "οδοσ")] {
            assert_eq!(fold_name(a), fold_name(b), "{a} {b}");
        }
        // hidden characters, other spaces, and two accents in either order
        for other in ["\u{feff}Einkauf", "Einkauf\u{200b}", "Ein\u{ad}kauf", "Einkauf\u{e0061}", " Einkauf ", "\u{2060} EINKAUF"] {
            assert_eq!(fold_name(other), "einkauf", "{other:?}");
        }
        assert_eq!(fold_name("Schule \u{a0} Mathe"), fold_name("Schule Mathe"));
        assert_ne!(fold_name("Schule Mathe"), fold_name("SchuleMathe"));
        assert_eq!(fold_name("a\u{323}\u{301}"), fold_name("a\u{301}\u{323}"));
        for (a, b) in [("Cafe", COMPOSED), ("Käse", "Kase"), ("Käse", "Kaese"), ("ısı", "isi"), ("Notiz 1", "Notiz 01")] {
            assert_ne!(fold_name(a), fold_name(b), "{a} {b}");
        }
    }

    #[test]
    fn a_search_ignores_accents_too() {
        for (a, b) in [("Ä", "a"), ("KÄSE", "kase"), (COMPOSED, "cafe"), (DECOMPOSED, "CAFE"), ("Straße", "strasse"), ("Ệ", "e"), ("Do\u{ad}nau", "donau")] {
            assert_eq!(fold_search(a), fold_search(b), "{a} {b}");
        }
        // a mark that is part of the letter and no accent stays
        assert_ne!(fold_search("が"), fold_search("か"));
    }

    #[test]
    fn folding_twice_changes_nothing() {
        // every script with upper and lower case lies below this
        for c in ('\0'..'\u{20000}').filter(|c| !c.is_ascii_digit()) {
            let text = c.to_string();
            for fold in [fold_name, fold_search] {
                assert_eq!(fold(&fold(&text)), fold(&text), "{c:?}");
            }
        }
    }

    #[test]
    fn numbers_and_accents_sort_as_a_person_expects() {
        let expected = [
            "", "007", "7", "7a", "Apfel", "apfel", "Äpfel", "Apfel 2", "Notiz", "Notiz 1.9", "Notiz 1.10", "Notiz 2",
            "notiz 10", "Notiz 18446744073709551616", "Notiz a", "\u{feff}Salz", "Straße 3", "Strasse 20", "Übung", "Zucker",
        ];
        let mut names = expected;
        names.reverse();
        names.sort_by_cached_key(|n| natural_key(n));
        assert_eq!(names, expected);
    }
}
