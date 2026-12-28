//! What stands on both sides of an "und" and is one request all the same: "Lösch Milch und Brot von der Einkaufsliste",
//! "Schreib Milch und Käse auf die Einkaufsliste".

use super::Engine;
use crate::lang::LangPack;
use crate::reply::{Reply, ReplyKind};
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

    /// Whether a request of its own begins at `at`, behind a comma or a period: "Setz Eier auf die Liste, stell einen
    /// Timer". Both sides have to begin like one, or what only goes on with the first would be cut off it.
    pub(super) fn starts_anew(&self, utt: &Utterance, at: usize, lang: &LangPack) -> bool {
        let before = &utt.tokens[at - 1];
        let negated = || utt.tokens.iter().any(|t| lang.negation.word.0.is_match(&t.norm));
        // "Erinnere mich daran, stell …" goes on with what it is about
        if !(before.sep || before.stop) || lang.negation.content.0.is_match(&before.norm) || negated() {
            return false;
        }
        let asked = |part: &[Token], classifier_too: bool| {
            let words = Utterance::new(&part.iter().map(|t| t.orig.as_str()).collect::<Vec<_>>().join(" "), lang);
            lang.negation.request.0.is_match(&words.norm).then(|| self.intent_of(&words, lang, classifier_too)).flatten()
        };
        let closed = |(skill, name): &(usize, String)| self.skills[*skill].manifest.intents.iter().any(|i| i.id == *name && i.closed);
        let refers_back = || utt.tokens[at..].iter().any(|t| lang.negation.refers_back.0.is_match(&t.norm));
        !refers_back() && asked(&utt.tokens[..at], true).is_some_and(|first| closed(&first)) && asked(&utt.tokens[at..], false).is_some()
    }

    /// "Setz Eier auf die Liste, erinnere mich um 9 an Oma" where the first has to ask which list: the second is done, and
    /// the question comes behind it, so that the next answer is for it. `None` when both would ask.
    pub(super) fn ask_behind(&mut self, first: &str, second: &str, code: &str) -> Option<Reply> {
        self.pending = None;
        let done = self.answer(second, code);
        if matches!(done.kind, ReplyKind::Question | ReplyKind::Unhandled) {
            self.pending = None;
            return None;
        }
        let asked = self.answer(first, code);
        let mut both = Reply::new(asked.kind, format!("{} {}", done.text, asked.text));
        both.card = done.card.or(asked.card);
        both.skill = asked.skill;
        both.intent = asked.intent;
        Some(both)
    }
}
