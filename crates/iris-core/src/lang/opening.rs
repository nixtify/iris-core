//! What is said before the request: "Kein Problem, mach das Licht an".

use super::LangPack;
use crate::text::Utterance;

impl LangPack {
    /// `text` without what it begins with before it comes to the request (`dialog.opening`), or as it is. The two are apart
    /// when a comma or full stop is between them, or when the rest begins as a request. `freely`: a comma is enough.
    pub(crate) fn without_opening<'a>(&self, text: &'a str, freely: bool) -> &'a str {
        let words = Utterance::words(text).join(" ");
        let Some(found) = self.dialog.opening.as_ref().and_then(|p| p.0.captures(&words)) else { return text };
        let Some(opening) = found.iter().skip(1).flatten().next() else { return text };
        let mut left = opening.as_str().split(' ').count();
        let mut rest = text.trim_start();
        let mut apart = false;
        while left > 0 {
            let Some((piece, after)) = rest.split_once(char::is_whitespace) else { return text };
            left -= usize::from(!Utterance::words(piece).is_empty());
            apart = piece.ends_with([',', ';', '.', '!']);
            rest = after.trim_start();
        }
        let request = || self.negation.request.0.is_match(&Utterance::words(rest).join(" "));
        if (apart && freely) || request() { rest } else { text }
    }
}
