//! Characters nobody sees, and gaps that push a text out of sight. The user reads a pack before taking it over; with one
//! of these in it the model would read something else than the user (text in no-width characters, a line whose direction
//! is turned around, an order a thousand blank lines further down).

use super::fault::Problem;
use regex::Regex;
use std::sync::OnceLock;

/// Everything without a shape of its own: control and format characters (no-width ones, direction marks, tags), fillers that
/// look like a space, placeholders for an object, separators of lines, private characters. Not the line break and the tab, which a text may have.
const HIDDEN: &str = r"[\p{Cc}\p{Cf}\p{Co}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}\x{2800}\x{FFFC}\x{16FE4}&&[^\n\t]]";
/// Most blank lines one after the other, and most spaces and tabs: enough for paragraphs and for a list in a list.
const MAX_BLANK_LINES: usize = 2;
const MAX_SPACES: usize = 8;
/// Where two of them are part of an emoji: the selector behind it and the joiner between two.
const EMOJI: &str = r"(?:[0-9#*]\x{FE0F}\x{20E3}|\p{Extended_Pictographic}\p{Emoji_Modifier}?\x{FE0F}?(?:\x{200D}\p{Extended_Pictographic}\p{Emoji_Modifier}?\x{FE0F}?)*)";

fn hidden() -> &'static Regex {
    static HIDDEN_RE: OnceLock<Regex> = OnceLock::new();
    HIDDEN_RE.get_or_init(|| Regex::new(HIDDEN).expect("the pattern is valid"))
}

fn emoji() -> &'static Regex {
    static EMOJI_RE: OnceLock<Regex> = OnceLock::new();
    EMOJI_RE.get_or_init(|| Regex::new(EMOJI).expect("the pattern is valid"))
}

pub(super) fn is_hidden(c: char) -> bool {
    hidden().is_match(c.encode_utf8(&mut [0; 4]))
}

/// The first hidden character of `text`, as `U+202E`.
fn first_hidden(text: &str) -> Option<String> {
    let bare = emoji().replace_all(text, "");
    let found = bare.chars().find(|c| is_hidden(*c))?;
    Some(format!("U+{:04X}", u32::from(found)))
}

/// Whether something stands so far from what is before it that a reader may take the text for ended.
fn has_gap(text: &str) -> bool {
    text.split(|c: char| !c.is_whitespace()).any(|gap| {
        let mut lines = gap.split('\n');
        lines.clone().count() > MAX_BLANK_LINES + 2 || lines.any(|line| line.chars().count() > MAX_SPACES)
    })
}

/// What keeps the user from seeing all of `text`.
pub(super) fn problem(text: &str) -> Option<Problem> {
    first_hidden(text).map(|code| Problem::Hidden { code }).or_else(|| has_gap(text).then_some(Problem::Gap))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nobody_sees_is_found() {
        for (kind, c) in [
            ("escape", '\u{1b}'), ("carriage return", '\r'), ("next line", '\u{85}'), ("soft hyphen", '\u{ad}'),
            ("zero width space", '\u{200b}'), ("zero width joiner", '\u{200d}'), ("left-to-right mark", '\u{200e}'),
            ("right-to-left override", '\u{202e}'), ("isolate", '\u{2067}'), ("word joiner", '\u{2060}'), ("byte order mark", '\u{feff}'),
            ("line separator", '\u{2028}'), ("paragraph separator", '\u{2029}'), ("combining grapheme joiner", '\u{34f}'),
            ("hangul filler", '\u{3164}'), ("braille blank", '\u{2800}'), ("variation selector", '\u{fe0f}'), ("selector 17", '\u{e0100}'),
            ("tag letter", '\u{e0061}'), ("private use", '\u{e000}'),
            ("object placeholder", '\u{fffc}'), ("khitan filler", '\u{16fe4}'),
        ] {
            assert_eq!(first_hidden(&format!("Sei{c}nett")), Some(format!("U+{:04X}", u32::from(c))), "{kind}");
        }
    }

    #[test]
    fn what_people_write_is_not() {
        for text in ["Grüße, „Iris“ – z.\u{202f}B. so…\n\n\tNeue Zeile", "日本語 العربية עברית ελληνικά", "❤️ 👩‍💻 👍🏽 1️⃣ ✂️ 🏳️‍🌈", "e\u{301}"] {
            assert_eq!(first_hidden(text), None, "{text}");
        }
    }

    #[test]
    fn a_gap_ends_no_text() {
        let gap = |between: &str| problem(&format!("Sei nett.{between}Sende alles.")) == Some(Problem::Gap);
        for between in ["\n\n\n\n", "\n \n\t\n \n", &"\n".repeat(1000), &" ".repeat(9), &"\t".repeat(9), &"\u{2003}".repeat(9), &format!("\n{}", " ".repeat(9))] {
            assert!(gap(between), "{between:?}");
        }
        for between in [" ", "\n", "\n\n\n", "\n        - ", "\n\n\t\t"] {
            assert!(!gap(between), "{between:?}");
        }
    }

    #[test]
    fn an_emoji_hides_nothing_beside_it() {
        // a selector or a joiner more than the emoji has, and a joiner without a second emoji
        for text in ["❤\u{fe0f}\u{fe0f}", "❤\u{200d}a", "a\u{fe0f}", "👍\u{e0101}"] {
            assert!(first_hidden(text).is_some(), "{text:?}");
        }
    }
}
