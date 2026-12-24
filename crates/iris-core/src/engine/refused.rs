//! "Ruf Anna nicht an": what the app would carry out itself, had the core not understood the "not". The network hears
//! only that it is about a call.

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
    let own = labels::refused(label, &lang.code);
    let refused = match own {
        Some(own) => !is_quoted(utt, lang) && denied.iter().any(|&c| own.0.is_match(&text(c))),
        // "Ruf Anna nicht an, ruf Ben an": there is something left to do
        None => denied.len() == clauses.len() && lang.negation.refused.0.is_match(&text(0)),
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

/// The clauses with a "not" that is not harmless ("vergiss nicht"). One that only gives the reason for the others is none of
/// them ("Mach lauter, ich höre nichts").
fn denied_in(clauses: &[Range<usize>], utt: &Utterance, lang: &LangPack) -> Vec<usize> {
    let not = &lang.negation;
    let covers = |p: &Pattern, i: usize| p.0.find_iter(&utt.norm).any(|m| utt.token_range(m.range()).contains(&i));
    let denies = |c: &usize, reasons: bool| {
        clauses[*c].clone().any(|i| not.word.0.is_match(&utt.tokens[i].norm) && !covers(&not.harmless, i) && !covers(&not.harmless_making, i) && !(reasons && covers(&not.harmless_ending, i)))
    };
    let denied: Vec<usize> = (0..clauses.len()).filter(|c| denies(c, false)).collect();
    if denied.len() == clauses.len() {
        return denied;
    }
    let reason = |c: &usize| not.reason.0.is_match(&utt.norms()[clauses[*c].clone()].join(" "));
    denied.into_iter().filter(|c| denies(c, true) && !reason(c)).collect()
}

/// "Merk dir: nicht vor 9 anrufen": what stands behind the colon is the content.
fn is_quoted(utt: &Utterance, lang: &LangPack) -> bool {
    utt.raw.split_once(": ").is_some_and(|(before, _)| !Utterance::words(before).iter().any(|w| lang.negation.word.0.is_match(w)))
}
