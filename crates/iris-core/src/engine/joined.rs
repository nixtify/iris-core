//! What stands on both sides of an "und" and is one request all the same: "Lösch Milch und Brot von der Einkaufsliste",
//! "Schreib Milch und Käse auf die Einkaufsliste".

use super::Engine;
use crate::lang::LangPack;
use crate::skill::Slots;
use crate::text::{Token, Utterance};

impl Engine {
    /// Whether `before` is only the beginning of the request that ends with `last` behind the "und" ([`Intent::ends`]).
    /// `whole`: the patterns that fit the sentence.
    pub(super) fn begins(&self, before: &Utterance, last: &(usize, String), whole: &[(usize, String, Slots)], lang: &LangPack) -> bool {
        let reg = &self.skills[last.0];
        let ends = |intent: &str| reg.manifest.intents.iter().any(|i| i.id == last.1 && i.ends.iter().any(|e| e == intent));
        let own = self.grammar(before, lang);
        whole.iter().any(|(skill, intent, _)| *skill == last.0 && ends(intent))
            && own.iter().all(|(skill, ..)| *skill != last.0)
            && (own.is_empty() || reg.langs.get(&lang.code).and_then(|l| l.expressions.get("begins")).is_some_and(|re| re.is_match(&before.norm)))
    }

    /// Whether what stands behind the joiner `at`, up to a comma, another joiner or the end, only completes the request
    /// `first` before it ([`Intent::completes`]). Not when that one is `whole` already, or may be for another skill:
    /// "Lösch den Timer".
    pub(super) fn completes(&self, tokens: &[Token], at: usize, first: &(usize, String), lang: &LangPack) -> bool {
        let intent = |part: &[Token]| {
            let part: Vec<&str> = part.iter().map(|t| t.orig.as_str()).collect();
            self.intent_of(&Utterance::new(&part.join(" "), lang), lang, false)
        };
        let before = Utterance::new(&tokens[..at].iter().map(|t| t.orig.as_str()).collect::<Vec<_>>().join(" "), lang);
        let whole = self.skills[first.0].langs.get(&lang.code).and_then(|l| l.expressions.get("whole")).is_some_and(|re| re.is_match(&before.norm));
        if whole || self.grammar(&before, lang).iter().any(|(skill, ..)| *skill != first.0) {
            return false;
        }
        let completing = |(skill, name): (usize, String)| skill == first.0 && self.skills[skill].manifest.intents.iter().any(|i| i.id == name && i.completes);
        let mut ends = (at + 2..=tokens.len()).filter(|&end| tokens[end - 1].sep || tokens.get(end).is_none_or(|t| lang.dialog.joiners.contains(&t.norm)));
        ends.any(|end| intent(&tokens[at + 1..end]).is_some_and(completing) && intent(&tokens[..end]).as_ref() == Some(first))
    }
}
