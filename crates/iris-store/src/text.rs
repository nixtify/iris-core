//! Names and titles as text: cleaning them, comparing them, folding them for a search, and their natural order.
//! Folders, lists, sections and tags share these rules, so a name means the same everywhere.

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
/// those that reverse text go, and a long name ends after the last word that fits. `None` when nothing is left.
pub fn repair_name(raw: &str, max: usize) -> Option<String> {
    if let Ok(name) = clean_name(raw, max) {
        return Some(name);
    }
    let kept = raw.chars().filter(|c| !reverses_text(*c)).map(|c| if breaks_line(c) { ' ' } else { c });
    let words = kept.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let end = match words.char_indices().nth(max) {
        None => words.len(),
        Some((limit, ' ')) => limit,
        // a single long word has no better place to end
        Some((limit, _)) => words[..limit].rfind(' ').unwrap_or(limit),
    };
    Some(words[..end].to_string()).filter(|name| !name.chars().all(is_blank))
}

/// Control characters, and the two line breaks Unicode does not count among them.
fn breaks_line(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

fn reverses_text(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// White space, and characters without a picture of their own. Next to others they are fine (an emoji of a family is
/// held together by them), but a name of nothing else looks empty.
fn is_blank(c: char) -> bool {
    c.is_whitespace()
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}'
            | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}')
}

/// Two names are the same when their folded forms are: the case does not count ("Straße" and "STRASSE"), nor how an
/// accent is encoded. The accent itself does: "Cafe" and "Café" are two names.
pub fn fold_name(name: &str) -> String {
    fold_case(name.nfd())
}

/// The form in which a search compares: like [`fold_name`], and without accents, so "kase" finds "Käse".
pub fn fold_search(text: &str) -> String {
    fold_case(text.nfd().filter(|c| !matches!(c, '\u{300}'..='\u{36f}')))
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
    folded: String,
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
    NaturalKey { parts, folded: fold_name(name), name: name.to_string() }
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
        assert_eq!(repaired(&"ü".repeat(100), 80), "ü".repeat(80));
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
    fn names_are_the_same_whatever_the_case_and_the_encoding() {
        for (a, b) in [("Straße", "STRASSE"), ("STRAẞE", "strasse"), ("Übung", "ÜBUNG"), (COMPOSED, DECOMPOSED), ("ΟΔΟΣ", "οδος"), ("ΟΔΟΣ", "οδοσ")] {
            assert_eq!(fold_name(a), fold_name(b), "{a} {b}");
        }
        for (a, b) in [("Cafe", COMPOSED), ("Käse", "Kase"), ("Käse", "Kaese"), ("ısı", "isi"), ("Notiz 1", "Notiz 01")] {
            assert_ne!(fold_name(a), fold_name(b), "{a} {b}");
        }
    }

    #[test]
    fn a_search_ignores_accents_too() {
        for (a, b) in [("Ä", "a"), ("KÄSE", "kase"), (COMPOSED, "cafe"), (DECOMPOSED, "CAFE"), ("Straße", "strasse"), ("Ệ", "e")] {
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
            "notiz 10", "Notiz 18446744073709551616", "Notiz a", "Straße 3", "Strasse 20", "Übung", "Zucker",
        ];
        let mut names = expected;
        names.reverse();
        names.sort_by_cached_key(|n| natural_key(n));
        assert_eq!(names, expected);
    }
}
