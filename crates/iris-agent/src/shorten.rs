//! Making a text fit into its room without taking a word apart.

use crate::budget::bytes;

/// The beginning of `text` that fits into `tokens`, up to the end of a word, with "…" when something is missing.
pub(crate) fn shorten(text: &str, tokens: usize) -> String {
    const MARK: &str = "…";
    let text = text.trim();
    if text.len() <= bytes(tokens) {
        return text.to_string();
    }
    let most = bytes(tokens).saturating_sub(MARK.len());
    let end = (0..=most).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
    // a text without spaces is cut anywhere
    let word = text[..end].rfind(char::is_whitespace).filter(|at| at * 2 >= end).unwrap_or(end);
    format!("{}{MARK}", text[..word].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::estimate;

    #[test]
    fn a_text_fits_and_ends_with_a_word() {
        assert_eq!(shorten(" Hallo Welt ", 4), "Hallo Welt");
        assert_eq!(shorten("Übung macht den Meister", 6), "Übung macht…");
        for tokens in 1..9 {
            for text in ["äöüäöüäöüäöüäöü", "Übung macht den Meister", "🙂🙂🙂🙂🙂🙂🙂🙂"] {
                assert!(estimate(&shorten(text, tokens)) <= tokens, "{text} in {tokens}");
            }
        }
    }
}
