//! Which note a sentence means that deletes one. Without a model nobody else would notice the wrong one, so only
//! the whole text deletes at once, and what is only similar is asked about with its real text.

use iris_core::{Card, Cx, Entry, EntryKind, Reply, Utterance};
use serde_json::json;

/// What the sentence names among the notes.
pub(super) enum Spoken {
    /// This one: its whole text was said.
    Certain(Entry),
    /// Only this one has all that was said, but it says more ("Milch" for "Milch kaufen" or "Hafermilch").
    Perhaps(Entry),
    /// These have it as well as each other. None: `[]`.
    Several(Vec<Entry>),
}

/// The words that are part of the request are none of the note (`remove_noise` of the language file).
pub(super) fn find(cx: &Cx, notes: &[Entry]) -> Spoken {
    let noise = cx.list("remove_noise");
    let names = |words: Vec<String>| words.into_iter().filter(|w| !noise.contains(w)).collect::<Vec<_>>();
    let said = names(cx.utt.tokens.iter().map(|t| t.norm.clone()).collect());
    let fitting = |fits: &dyn Fn(&Entry) -> bool| notes.iter().filter(|n| !said.is_empty() && fits(n)).cloned().collect::<Vec<_>>();
    let whole = fitting(&|n| names(Utterance::words(&n.title)) == said);
    // two that read the same are the same to the user
    if let Some(first) = whole.first().filter(|first| whole.iter().all(|n| n.title == first.title)) {
        return Spoken::Certain(first.clone());
    }
    let words = fitting(&|n| {
        let title = Utterance::words(&n.title);
        said.iter().all(|w| title.contains(w))
    });
    let parts = fitting(&|n| {
        let title = n.title.to_lowercase();
        said.iter().all(|w| title.contains(w.as_str()))
    });
    match (words.as_slice(), parts.as_slice()) {
        // a whole word goes before a part of one
        ([one], _) | ([], [one]) => Spoken::Perhaps(one.clone()),
        _ => Spoken::Several(parts),
    }
}

/// "Should I delete this one?"
pub(super) fn ask(cx: &mut Cx, note: Entry) -> Reply {
    cx.ask("remove.confirm", json!({"id": note.id, "title": note.title}));
    Reply::question(cx.msg("confirm_one", &[("title", &note.title)])).with_card(Card::Entries { title: cx.msg("card_title", &[]), items: vec![note] })
}

/// The answer to it. The yes is for the note in the question: if it is gone or says something else by now, nothing is
/// deleted. `None` for another sentence, which is then a request of its own.
pub(super) fn answered(cx: &mut Cx) -> Option<Reply> {
    if cx.lang.dialog.is_no(&cx.utt.norm) {
        return Some(Reply::done(cx.msg("kept_one", &[])));
    }
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return None;
    }
    let asked = cx.store.all(Some(EntryKind::Note)).into_iter().find(|n| cx.state["id"] == n.id && cx.state["title"] == n.title);
    Some(match asked {
        Some(note) => super::delete(cx, &note),
        None => Reply::failed(cx.msg("not_found", &[])),
    })
}
