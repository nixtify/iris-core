//! "Lösch die Milch" when no entry is called "Milch": what is only similar ("Hafermilch") is asked about with its real
//! name, and the yes is for that entry.

use super::mark::{delete, really, refers_to_a_list, remove};
use super::names::named_in;
use super::{apart, in_list_phrase, spoken, All};
use crate::denied;
use crate::lists::delete::{id_of, keys};
use crate::workspace::{Access, Outcome};
use iris_core::{Cx, Entry, Reply, Utterance};
use serde_json::json;

/// Shorter words would be in too many names.
pub(super) const SHORTEST: usize = 3;

/// The words of the sentence that can be a name: neither the phrase that names a list nor a word of the request
/// (`remove_noise`).
pub(super) fn said(cx: &Cx) -> Vec<String> {
    let noise = cx.list("remove_noise");
    cx.utt.norms().into_iter().zip(in_list_phrase(cx)).filter(|(w, phrase)| !phrase && !noise.iter().any(|n| n == w)).map(|(w, _)| w.to_string()).collect()
}

/// Whether something is said about the entries in `hits` beside their names: "Lösch die Buttermilch, die Hafermilch
/// brauchen wir noch". With one entry it is a reason ("Lösch die Milch, die brauchen wir nicht"),
/// with several it may be about which of them. What stands in a part of its own without any of them is not counted.
pub(super) fn more_said(cx: &Cx, hits: &[Entry]) -> bool {
    if hits.len() < 2 {
        return false;
    }
    let (noise, both, separators) = (cx.list("remove_noise"), cx.list("both"), cx.list("separators"));
    let mut name = vec![false; cx.utt.len()];
    hits.iter().for_each(|e| denied::mark_phrase(cx.utt, &e.title, &mut name));
    // "Lass die Milch drauf, lösch …" is understood
    let (phrase, stays) = (in_list_phrase(cx), denied::stays(cx));
    let part = |tokens: &[usize]| {
        let more = |i: &usize| !name[*i] && !phrase[*i] && !stays[*i] && !noise.contains(&cx.utt.tokens[*i].norm) && !both.contains(&cx.utt.tokens[*i].norm);
        tokens.iter().any(|i| name[*i]) && tokens.iter().any(more)
    };
    let all: Vec<usize> = (0..cx.utt.len()).collect();
    all.split(|i| !name[*i] && separators.contains(&cx.utt.tokens[*i].norm)).any(part)
}

/// The question about the open entries that have every word of the sentence in their name. `None` when there are none.
pub(super) fn ask(store: &Access, all: &All, cx: &mut Cx) -> Outcome<Option<Reply>> {
    let (list, said) = (all.named(cx), said(cx));
    if said.is_empty() || said.iter().any(|w| w.chars().count() < SHORTEST) {
        return Ok(None);
    }
    let similar = |e: &&Entry| list.as_ref().is_none_or(|l| *l == e.collection) && said.iter().all(|w| e.title.to_lowercase().contains(w.as_str()));
    let fitting: Vec<Entry> = all.open().filter(similar).cloned().collect();
    if fitting.is_empty() { Ok(None) } else { ask_about(store, cx, &fitting).map(Some) }
}

/// Asks whether the one entry goes, or which of several. Several that no word could tell apart go together or not at all.
pub(super) fn ask_about(store: &Access, cx: &mut Cx, entries: &[Entry]) -> Outcome<Reply> {
    let (asked, count) = keys(store, cx, entries.iter().map(|e| &e.id))?;
    let names = apart::labels(cx, &apart::told(store, cx, entries)?);
    Ok(match entries {
        [one] if count == 1 => {
            cx.ask("remove.confirm", json!({ "asked": asked }));
            Reply::question(cx.msg("confirm_one", &[("item", &one.title), ("list", &one.collection)]))
        }
        _ if names.iter().all(|name| *name == names[0]) => really(cx, &names, &asked, count),
        _ => {
            cx.ask("remove.which", json!({ "asked": asked }));
            Reply::question(cx.msg("ask_which", &[("items", &spoken(cx, &names))]))
        }
    })
}

/// The answer to "which entry do you mean?". Only the name or what the question told of one ("die laktosefreie", "die von
/// Rewe") alone, or several with "und", deletes: "Die Hafermilch bleibt" has it too, and then everything stays. "Beide" is
/// for the entries of the question. Part of a name is asked about, and anything else is a request of its own (`None`); with
/// a list in it it would be one to add something, so there everything stays.
pub(super) fn which(store: &Access, cx: &mut Cx) -> Outcome<Option<Reply>> {
    let all = All::of(store, cx)?;
    let (list, said) = (all.named(cx), said(cx));
    let both = cx.list("both");
    if !said.is_empty() && said.iter().all(|w| both.contains(w)) {
        return confirmed(store, cx).map(Some);
    }
    let there: Vec<&Entry> = all.open().filter(|e| list.as_ref().is_none_or(|l| *l == e.collection)).collect();
    let asked = apart::told(store, cx, &there.iter().filter(|e| in_question(cx, &e.id)).map(|e| (*e).clone()).collect::<Vec<_>>())?;
    let called = |words: &[String]| {
        let so = |e: &Entry| !words.is_empty() && Utterance::words(&e.title) == words;
        let mut found: Vec<Entry> = asked.iter().map(|told| &told.entry).filter(|e| so(e)).cloned().collect();
        if found.is_empty() {
            found = there.iter().filter(|e| so(e)).map(|e| (*e).clone()).collect();
        }
        if found.is_empty() {
            found = apart::meant(&asked, words).into_iter().map(|told| told.entry.clone()).collect();
        }
        Some(found).filter(|found| !found.is_empty())
    };
    let one_by_one = || said.split(|w| cx.list("separators").contains(w)).map(called).collect::<Option<Vec<_>>>();
    // "die auf der Einkaufsliste", when only one of them is there
    let by_list = || asked.first().filter(|_| said.is_empty() && list.is_some() && asked.len() == 1).map(|told| vec![vec![told.entry.clone()]]);
    if let Some(parts) = called(&said).map(|found| vec![found]).or_else(one_by_one).or_else(by_list) {
        let mut entries: Vec<Entry> = Vec::new();
        let mut clear = true;
        for part in parts {
            clear &= apart::alike(&apart::told(store, cx, &part)?);
            entries.extend(part.into_iter().filter(|e| entries.iter().all(|other| other.id != e.id)).collect::<Vec<_>>());
        }
        return if clear { remove(store, cx, &entries) } else { ask_about(store, cx, &entries) }.map(Some);
    }
    let stays = list.is_some() || !named_in(&all, None, &cx.utt.norms()).is_empty();
    Ok(ask(store, &all, cx)?.or_else(|| stays.then(|| Reply::done(cx.msg("kept", &[])))))
}

/// Whether the question was about the entry with this id.
fn in_question(cx: &Cx, id: &str) -> bool {
    let asked = cx.state["asked"].as_array().into_iter().flatten().filter_map(|key| key.as_str());
    asked.filter_map(id_of).any(|asked| asked == id)
}

/// The answer to "should I delete this one?", or several with what is below them. `None` for another sentence, which is then
/// a request of its own, as in [`which`].
pub(super) fn answered(store: &Access, cx: &mut Cx) -> Outcome<Option<Reply>> {
    if cx.lang.dialog.is_yes(&cx.utt.norm) {
        return confirmed(store, cx).map(Some);
    }
    let several = cx.state["asked"].as_array().is_some_and(|asked| asked.len() > 1);
    let no = cx.lang.dialog.is_no(&cx.utt.norm) || All::of(store, cx)?.named(cx).is_some();
    Ok(no.then(|| Reply::done(cx.msg(if several { "kept" } else { "kept_one" }, &[]))))
}

/// Deletes the entries of the question that are still as they were.
fn confirmed(store: &Access, cx: &mut Cx) -> Outcome<Reply> {
    let asked: Vec<String> = serde_json::from_value(cx.state["asked"].clone()).unwrap_or_default();
    delete(store, cx, &asked)
}

/// The question a sentence leads to that no other skill took ([`iris_core::Skill::guess`]).
pub(super) fn guess(store: &Access, cx: &mut Cx) -> Outcome<Option<Reply>> {
    let all = All::of(store, cx)?;
    if refers_to_a_list(&all, cx) { Ok(None) } else { ask(store, &all, cx) }
}
