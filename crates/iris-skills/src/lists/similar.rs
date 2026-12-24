//! "Lösch die Milch" without a model, when no entry is called "Milch": what is only similar ("Hafermilch") is asked about
//! with its real name, and the yes is for that entry.

use super::{named, open, spoken};
use iris_core::{Cx, Entry, Reply};
use serde_json::json;

/// Shorter words would be in too many names.
pub(super) const SHORTEST: usize = 3;

/// The question about the open entries that have every word of the sentence in their name, besides the words of the request
/// (`remove_noise`). `None` when there are none.
pub(super) fn ask(cx: &mut Cx) -> Option<Reply> {
    let (list, in_phrase, noise) = (named(cx), super::in_list_phrase(cx), cx.list("remove_noise"));
    let said: Vec<&str> = cx.utt.norms().into_iter().zip(in_phrase).filter(|(w, phrase)| !phrase && !noise.iter().any(|n| n == w)).map(|(w, _)| w).collect();
    if said.is_empty() || said.iter().any(|w| w.chars().count() < SHORTEST) {
        return None;
    }
    let similar = |e: &Entry| list.as_ref().is_none_or(|l| *l == e.collection) && said.iter().all(|w| e.title.to_lowercase().contains(w));
    let fitting: Vec<Entry> = open(cx).into_iter().filter(similar).collect();
    match fitting.as_slice() {
        [] => None,
        [one] => {
            let question = cx.msg("confirm_one", &[("item", &one.title), ("list", &one.collection)]);
            cx.ask("remove.confirm", json!({"id": one.id, "title": one.title, "list": one.collection}));
            Some(Reply::question(question))
        }
        several => {
            let items = spoken(cx, &several.iter().map(|e| e.title.clone()).collect::<Vec<_>>());
            cx.ask("remove.which", json!({}));
            Some(Reply::question(cx.msg("ask_which", &[("items", &items)])))
        }
    }
}

/// The answer to "should I delete this one?". If it is gone or has another name or list by now, nothing is deleted.
/// `None` for another sentence, which is then a request of its own.
pub(super) fn answered(cx: &mut Cx) -> Option<Reply> {
    if cx.lang.dialog.is_no(&cx.utt.norm) {
        return Some(Reply::done(cx.msg("kept_one", &[])));
    }
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return None;
    }
    let asked = open(cx).into_iter().find(|e| cx.state["id"] == e.id && cx.state["title"] == e.title && cx.state["list"] == e.collection);
    let Some(entry) = asked else { return Some(Reply::failed(cx.msg("not_found", &[]))) };
    cx.store.delete(&entry.id);
    cx.remember("list", &entry.collection);
    Some(Reply::done(cx.messages.plural("removed", 1, &[("items", &entry.title)])))
}
