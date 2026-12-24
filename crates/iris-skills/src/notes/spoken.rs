//! Which note a sentence means that deletes one. Without a model nobody else would notice the wrong one, so only
//! the whole text deletes at once, and what is only similar is asked about with its real text.

use super::offline::{as_asked, card};
use crate::workspace::{Access, Outcome};
use iris_core::{Cx, Entry, Reply, Utterance};
use iris_store::notes::{self, note};
use iris_store::workspace::Table;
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

/// The words that are part of the request are none of the note (`remove_noise` of the language file). `same`: two
/// notes say the same, in their text too.
pub(super) fn find(cx: &Cx, notes: &[Entry], same: impl Fn(&Entry, &Entry) -> bool) -> Spoken {
    let noise = cx.list("remove_noise");
    let names = |words: Vec<String>| words.into_iter().filter(|w| !noise.contains(w)).collect::<Vec<_>>();
    let said = names(cx.utt.tokens.iter().map(|t| t.norm.clone()).collect());
    let fitting = |fits: &dyn Fn(&Entry) -> bool| notes.iter().filter(|n| !said.is_empty() && fits(n)).cloned().collect::<Vec<_>>();
    let whole = fitting(&|n| names(Utterance::words(&n.title)) == said);
    // two that say the same are the same to the user; under one title may stand two texts
    if let Some(first) = whole.first() {
        let all_same = whole.iter().all(|n| same(n, first));
        return if all_same { Spoken::Certain(first.clone()) } else { Spoken::Several(whole) };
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

/// "Should I delete this one?" `asked` is the note as it is now ([`as_asked`]).
pub(super) fn ask(cx: &mut Cx, note: Entry, asked: String) -> Reply {
    cx.ask("remove.confirm", json!({"id": note.id, "title": note.title, "asked": asked}));
    Reply::question(cx.msg("confirm_one", &[("title", &note.title)])).with_card(card(cx, vec![note]))
}

/// The answer to it. The yes is for the note in the question: if it is gone or says something else by now, nothing is
/// deleted. `None` for another sentence, which is then a request of its own.
pub(super) fn answered(store: &Access, cx: &mut Cx) -> Outcome<Option<Reply>> {
    if cx.lang.dialog.is_no(&cx.utt.norm) {
        return Ok(Some(Reply::done(cx.msg("kept_one", &[]))));
    }
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return Ok(None);
    }
    let said = |key: &str| cx.state[key].as_str().unwrap_or_default().to_string();
    let (id, title, asked) = (said("id"), said("title"), said("asked"));
    let deleted = store.write(cx, |e| {
        let same = e.get(Table::Note, &id)?.is_some() && notes::get(e, &id).map(|(note, text)| as_asked(&note, &text) == asked)?;
        if same {
            note::delete(e, &id)?;
        }
        Ok(same)
    })?;
    Ok(Some(if deleted { Reply::done(cx.msg("removed", &[("title", &title)])) } else { Reply::failed(cx.msg("not_found", &[])) }))
}
