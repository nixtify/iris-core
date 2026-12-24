//! Deleting notes for the assistant: what the user is asked about, and after the yes exactly that.

use crate::meant;
use iris_core::actions::Args;
use iris_core::{Cx, Entry, EntryKind, Reply, Target};
use serde_json::json;

/// The one note, or how many there are.
pub(super) fn resolve(action: &str, args: &Args, cx: &Cx) -> Option<Result<Target, Box<Reply>>> {
    match action {
        "note.remove" => Some(picked(cx, args.text("text")?).map(|note| Target::new(vec![note.id], json!({"text": note.title}), json!({})))),
        "note.clear" => {
            let ids: Vec<String> = cx.store.all(Some(EntryKind::Note)).into_iter().map(|n| n.id).collect();
            if ids.is_empty() {
                return Some(Err(Box::new(nothing_to_clear(cx))));
            }
            let count = json!({"count": ids.len()});
            Some(Ok(Target::new(ids, json!({}), count)))
        }
        _ => None,
    }
}

/// `note.remove`
pub(super) fn remove(cx: &mut Cx, text: &str) -> Reply {
    match picked(cx, text) {
        Ok(note) => {
            cx.store.delete(&note.id);
            Reply::done(cx.msg("removed", &[("title", &note.title)]))
        }
        Err(reply) => *reply,
    }
}

/// `note.clear`: a note made after the question was not in it, and stays.
pub(super) fn clear(cx: &mut Cx) -> Reply {
    let mut notes = cx.store.all(Some(EntryKind::Note));
    if let Some(confirmed) = cx.target() {
        notes.retain(|n| confirmed.contains(&n.id));
    }
    if notes.is_empty() {
        return nothing_to_clear(cx);
    }
    for n in &notes {
        cx.store.delete(&n.id);
    }
    Reply::done(cx.messages.plural("deleted_all", notes.len() as i64, &[])).with_data(json!({"deleted": notes.len()}))
}

fn nothing_to_clear(cx: &Cx) -> Reply {
    Reply::done(cx.msg("none", &[])).with_data(json!({"deleted": 0}))
}

/// The note the user confirmed, as long as it still says the same, or else the one that `text` names. Or the reply that
/// says why there is none, with the notes the model can choose from.
fn picked(cx: &Cx, text: &str) -> Result<Entry, Box<Reply>> {
    let notes = cx.store.all(Some(EntryKind::Note));
    let found = match cx.target() {
        Some(confirmed) => notes.iter().find(|n| confirmed.contains(&n.id) && n.title == text).cloned().ok_or_else(Vec::new),
        None => meant::one(&notes, text),
    };
    let choice = |n: &Entry| json!({"text": meant::beginning(&n.title)});
    found.map_err(|fitting| {
        Box::new(match fitting.is_empty() {
            true => Reply::failed(cx.msg("not_found", &[])).with_error("not_found", meant::offer("notes", &notes, choice)),
            false => Reply::failed(cx.lang.messages.get("action_unclear", &[])).with_error("ambiguous", meant::offer("choices", &fitting, choice)),
        })
    })
}
