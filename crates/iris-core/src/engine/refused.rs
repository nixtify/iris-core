//! "Ruf Anna nicht an": what the app would carry out itself, had the core not understood the "not". The network hears
//! only that it is about a call.

use super::Engine;
use crate::labels;
use crate::lang::LangPack;
use crate::reply::Reply;
use crate::text::Utterance;

/// The answer when `utt`, which the network takes for `label`, asks for it not to be done, or may do so. `None` when the
/// label does nothing, or no "not" is about it: then the app goes on.
pub(super) fn answer(label: &str, utt: &Utterance, lang: &LangPack) -> Option<Reply> {
    if !labels::acts(label) || !denied(utt, lang) {
        return None;
    }
    let own = labels::refused(label, &lang.code);
    let refused = own.unwrap_or(&lang.negation.refused).0.is_match(&utt.norm);
    let mut reply = match (refused, own) {
        (true, _) => Reply::done(lang.messages.get("left_alone", &[])),
        (false, None) => Reply::question(lang.messages.get("negation_unclear", &[])),
        // "Merk dir, Anna mag das nicht"
        (false, Some(_)) => return None,
    };
    reply.skill = "core".into();
    reply.intent = "refused".into();
    Some(reply)
}

impl Engine {
    /// Whether a sentence the app carries out itself rules something out: the answer to its question ("Welche Nummer?", "nicht
    /// die erste"), or what points back at something ("nicht nochmal"). The network hears only that it is an answer or points
    /// back, and what is ruled out is all that a search for a name, a place or a time finds in it: it would be taken for what
    /// is meant. `slot`: the value the app asked for, as in [`ConversationContext`](super::ConversationContext).
    pub fn rules_out(&self, text: &str, code: &str, slot: &str) -> bool {
        // words of the user's own keep their "not": "Anna mag keine Nüsse"
        let own_words = matches!(slot, "text" | "title");
        let Some(lang) = self.langs.get(code).filter(|_| !own_words) else { return false };
        let utt = Utterance::new(text, lang);
        denied(&utt, lang) || lang.dialog.has_exception(&utt.norm, &[])
    }
}

/// Whether a "not" stands in the sentence that is not harmless ("vergiss nicht").
fn denied(utt: &Utterance, lang: &LangPack) -> bool {
    let not = &lang.negation;
    let harmless = |i: usize| [&not.harmless, &not.harmless_making].into_iter().any(|p| p.0.find_iter(&utt.norm).any(|m| utt.token_range(m.range()).contains(&i)));
    // "No, call Anna": it answers something else
    let answers = usize::from(utt.tokens.first().is_some_and(|t| t.sep && lang.dialog.is_no(&t.norm)));
    (answers..utt.len()).any(|i| not.word.0.is_match(&utt.tokens[i].norm) && !harmless(i))
}
