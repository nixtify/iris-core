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
    /// Whether `text`, which the network takes for `label` and the app would carry out itself, names what is not meant. It does
    /// as the answer to a question of the app ("Welche Nummer?", "nicht die erste"), pointing back ("nicht nochmal") or as a
    /// request ("Bitte nicht nach Köln"). The network hears only what it is about, and the app would find in it just what is
    /// ruled out. `slot`: the value the app asked for, as in [`ConversationContext`](super::ConversationContext).
    pub fn rules_out(&self, label: &str, text: &str, code: &str, slot: &str) -> bool {
        let Some(lang) = self.langs.get(code) else { return false };
        let utt = Utterance::new(text, lang);
        let excepts = || lang.dialog.has_exception(&utt.norm, &[]);
        // the acts of a conversation ("op_pick") and "none" name no feature
        let request = labels::module(label).is_some_and(|m| m != "dialog");
        if request {
            // in a request with words of the user's own only the module knows which "not" is about it
            let own_words = labels::refused(label, code).is_some();
            return answer(label, &utt, lang).is_some() || (labels::acts(label) && !own_words && excepts());
        }
        // an answer in words of the user's own keeps its "not": "Anna mag keine Nüsse"
        !matches!(slot, "text" | "title") && (denied(&utt, lang) || excepts() || lang.negation.not_this_one.0.is_match(&utt.norm))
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
