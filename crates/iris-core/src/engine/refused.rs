//! "Ruf Anna nicht an": what the app would carry out itself, had the core not understood the "not". The network hears
//! only that it is about a call.

use super::Engine;
use crate::labels;
use crate::lang::{LangPack, Pattern};
use crate::reply::Reply;
use crate::text::Utterance;
use std::ops::Range;

/// The answer when `utt`, which the network takes for `label`, asks for it not to be done, or may do so. `None` when the
/// label does nothing, or no "not" is about it: then the app goes on.
pub(super) fn answer(label: &str, utt: &Utterance, lang: &LangPack) -> Option<Reply> {
    let clauses = clauses(utt, lang);
    let denied: Vec<usize> = denied_in(&clauses, utt, lang);
    if !labels::acts(label) || denied.is_empty() {
        return None;
    }
    let text = |c: usize| utt.norms()[clauses[c].clone()].join(" ");
    // "Spiel gerade nichts" as "Spiel nichts"
    let says = |p: &Pattern, c: usize| p.0.is_match(&text(c)) || p.0.is_match(lang.negation.filler.0.replace_all(&text(c), "").trim());
    let own = labels::refused(label, &lang.code);
    let refused = match own {
        Some(own) => !is_quoted(utt, lang) && denied.iter().any(|&c| says(own, c)),
        // "Ruf Anna nicht an, ruf Ben an": there is something left to do
        None => denied.len() == clauses.len() && says(&lang.negation.refused, 0),
    };
    // "Spiel Musik, lieber nicht"
    let taken_back = denied.iter().any(|&c| c > 0 && (lang.dialog.is_no(&text(c)) || lang.dialog.is_cancel(&text(c))));
    let mut reply = match (refused, own) {
        (true, _) => Reply::done(lang.messages.get("left_alone", &[])),
        // "Merk dir, Anna mag das nicht"
        (false, Some(_)) if !taken_back => return None,
        (false, _) => Reply::question(lang.messages.get("negation_unclear", &[])),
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
        if matches!(slot, "text" | "title") {
            return false;
        }
        // a reason counts here, because it may be the one against what was named: "Die erste, die geht nicht"
        clauses(&utt, lang).iter().any(|c| has_not(c, &utt, lang, false)) || excepts() || lang.negation.not_this_one.0.is_match(&utt.norm)
    }
}

/// The parts of the sentence between its commas, without a "No," in front that answers something else ("No, call Anna").
fn clauses(utt: &Utterance, lang: &LangPack) -> Vec<Range<usize>> {
    let mut from = usize::from(utt.tokens.first().is_some_and(|t| t.sep && lang.dialog.is_no(&t.norm)));
    let mut found = Vec::new();
    for to in (from..utt.len()).filter(|&i| utt.tokens[i].sep || i + 1 == utt.len()).map(|i| i + 1) {
        found.push(from..to);
        from = to;
    }
    found
}

/// Whether a "not" stands in the clause that is not harmless ("vergiss nicht"). `reasons`: nor one that belongs to a reason
/// for ending something ("ich brauche ihn nicht mehr").
fn has_not(clause: &Range<usize>, utt: &Utterance, lang: &LangPack, reasons: bool) -> bool {
    let not = &lang.negation;
    let covers = |p: &Pattern, i: usize| p.0.find_iter(&utt.norm).any(|m| utt.token_range(m.range()).contains(&i));
    clause.clone().any(|i| not.word.0.is_match(&utt.tokens[i].norm) && !covers(&not.harmless, i) && !covers(&not.harmless_making, i) && !covers(&not.asks_why, i) && !(reasons && covers(&not.harmless_ending, i)))
}

/// The clauses with a "not". One that only gives the reason for the others is none of them ("Mach lauter, ich höre nichts").
fn denied_in(clauses: &[Range<usize>], utt: &Utterance, lang: &LangPack) -> Vec<usize> {
    let denied: Vec<usize> = (0..clauses.len()).filter(|&c| has_not(&clauses[c], utt, lang, false)).collect();
    if denied.len() == clauses.len() {
        return denied;
    }
    let reason = |c: usize| lang.negation.reason.0.is_match(&utt.norms()[clauses[c].clone()].join(" "));
    denied.into_iter().filter(|&c| has_not(&clauses[c], utt, lang, true) && !reason(c)).collect()
}

/// "Merk dir: nicht vor 9 anrufen": what stands behind the colon is the content.
fn is_quoted(utt: &Utterance, lang: &LangPack) -> bool {
    utt.raw.split_once(": ").is_some_and(|(before, _)| !Utterance::words(before).iter().any(|w| lang.negation.word.0.is_match(w)))
}
