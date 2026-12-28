//! "Lösch die Milch" without a model, when no entry is called "Milch": what is only similar ("Hafermilch") is asked about
//! with its real name, and the yes is for that entry.

use super::{named, open, spoken};
use crate::{denied, meant};
use iris_core::{Cx, Entry, Reply, Utterance};
use serde_json::json;

/// Shorter words would be in too many names.
pub(super) const SHORTEST: usize = 3;

/// The words of the sentence that can be a name: neither the phrase that names a list nor a word of the request
/// (`remove_noise`).
pub(super) fn said(cx: &Cx) -> Vec<String> {
    let noise = cx.list("remove_noise");
    cx.utt.norms().into_iter().zip(super::in_list_phrase(cx)).filter(|(w, phrase)| !phrase && !noise.iter().any(|n| n == w)).map(|(w, _)| w.to_string()).collect()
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
    let (phrase, stays) = (super::in_list_phrase(cx), denied::stays(cx));
    let part = |tokens: &[usize]| {
        let more = |i: &usize| !name[*i] && !phrase[*i] && !stays[*i] && !noise.contains(&cx.utt.tokens[*i].norm) && !both.contains(&cx.utt.tokens[*i].norm);
        tokens.iter().any(|i| name[*i]) && tokens.iter().any(more)
    };
    let all: Vec<usize> = (0..cx.utt.len()).collect();
    all.split(|i| !name[*i] && separators.contains(&cx.utt.tokens[*i].norm)).any(part)
}

/// The question about the open entries that have every word of the sentence in their name. `None` when there are none.
pub(super) fn ask(cx: &mut Cx) -> Option<Reply> {
    let (list, said) = (named(cx), said(cx));
    if said.is_empty() || said.iter().any(|w| w.chars().count() < SHORTEST) {
        return None;
    }
    let similar = |e: &Entry| list.as_ref().is_none_or(|l| *l == e.collection) && said.iter().all(|w| e.title.to_lowercase().contains(w.as_str()));
    let fitting: Vec<Entry> = open(cx).into_iter().filter(similar).collect();
    ask_about(cx, &fitting)
}

/// Asks whether the one entry goes, or which of several. `None` for none.
pub(super) fn ask_about(cx: &mut Cx, entries: &[Entry]) -> Option<Reply> {
    match entries {
        [] => None,
        [one] => {
            let question = cx.msg("confirm_one", &[("item", &one.title), ("list", &one.collection)]);
            cx.ask("remove.confirm", json!({"id": one.id, "title": one.title, "list": one.collection}));
            Some(Reply::question(question))
        }
        several => {
            let items = spoken(cx, &several.iter().map(|e| e.title.clone()).collect::<Vec<_>>());
            cx.ask("remove.which", json!({ "asked": several.iter().map(meant::as_asked).collect::<Vec<_>>() }));
            Some(Reply::question(cx.msg("ask_which", &[("items", &items)])))
        }
    }
}

/// The answer to "which entry do you mean?". Only the name alone, or several with "und", deletes: "Die Hafermilch bleibt"
/// has it too, and then everything stays. "Beide" is for the entries of the question. Part of a name is asked about, and
/// anything else is a request of its own (`None`); with a list in it it would be one to add something, so there everything stays.
pub(super) fn which(cx: &mut Cx) -> Option<Reply> {
    let (list, said) = (named(cx), said(cx));
    let there: Vec<Entry> = open(cx).into_iter().filter(|e| list.as_ref().is_none_or(|l| *l == e.collection)).collect();
    let called = |words: &[String]| there.iter().find(|e| !words.is_empty() && Utterance::words(&e.title) == words).cloned();
    let one_by_one = || said.split(|w| cx.list("separators").contains(w)).map(called).collect::<Option<Vec<Entry>>>();
    let both = cx.list("both");
    if !said.is_empty() && said.iter().all(|w| both.contains(w)) {
        let asked = cx.state["asked"].as_array().cloned().unwrap_or_default();
        let entries: Vec<Entry> = there.into_iter().filter(|e| asked.iter().any(|a| *a == meant::as_asked(e))).collect();
        return Some(if entries.is_empty() { Reply::failed(cx.msg("not_found", &[])) } else { delete(cx, &entries) });
    }
    let stays = list.is_some() || !super::named_in(cx, None, &cx.utt.norms()).is_empty();
    match called(&said).map(|one| vec![one]).or_else(one_by_one) {
        Some(entries) => Some(delete(cx, &entries)),
        None => ask(cx).or_else(|| stays.then(|| Reply::done(cx.msg("kept", &[])))),
    }
}

fn delete(cx: &mut Cx, entries: &[Entry]) -> Reply {
    for entry in entries {
        cx.store.delete(&entry.id);
        cx.remember("list", &entry.collection);
    }
    let titles: Vec<String> = entries.iter().map(|e| e.title.clone()).collect();
    Reply::done(cx.messages.plural("removed", titles.len() as i64, &[("items", &spoken(cx, &titles))]))
}

/// The answer to "should I delete this one?". If it is gone or has another name or list by now, nothing is deleted.
/// `None` for another sentence, which is then a request of its own, as in [`which`].
pub(super) fn answered(cx: &mut Cx) -> Option<Reply> {
    if cx.lang.dialog.is_no(&cx.utt.norm) || (named(cx).is_some() && !cx.lang.dialog.is_yes(&cx.utt.norm)) {
        return Some(Reply::done(cx.msg("kept_one", &[])));
    }
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return None;
    }
    let asked = open(cx).into_iter().find(|e| cx.state["id"] == e.id && cx.state["title"] == e.title && cx.state["list"] == e.collection);
    Some(match asked {
        Some(entry) => delete(cx, &[entry]),
        None => Reply::failed(cx.msg("not_found", &[])),
    })
}
