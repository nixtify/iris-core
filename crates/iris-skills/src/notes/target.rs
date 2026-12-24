//! Deleting notes for the assistant: what the user is asked about, and after the yes exactly that.

use crate::{data, meant};
use iris_core::actions::Args;
use iris_core::{Cx, Entry, EntryKind, Reply, Target};
use serde_json::{json, Value};

/// The one note, or how many there are.
pub(super) fn resolve(action: &str, args: &Args, cx: &Cx) -> Option<Result<Target, Box<Reply>>> {
    match action {
        "note.remove" => Some(picked(cx, args.text("text")?).map(|note| Target::new(vec![note.id], json!({"text": note.title}), json!({})))),
        "note.clear" => {
            let keys: Vec<String> = cx.store.all(Some(EntryKind::Note)).iter().map(meant::as_asked).collect();
            if keys.is_empty() {
                return Some(Err(Box::new(nothing_to_clear(cx))));
            }
            let count = json!({"count": keys.len()});
            Some(Ok(Target::new(keys, json!({}), count)))
        }
        _ => None,
    }
}

/// `note.remove`
pub(super) fn remove(cx: &mut Cx, text: &str) -> Reply {
    match picked(cx, text) {
        Ok(note) => super::delete(cx, &note),
        Err(reply) => *reply,
    }
}

/// `note.clear`: a note that was made or changed after the question was not in it, and stays.
pub(super) fn clear(cx: &mut Cx) -> Reply {
    let notes = cx.store.all(Some(EntryKind::Note));
    let (gone, left): (Vec<Entry>, Vec<Entry>) = notes.into_iter().partition(|n| cx.target().is_none_or(|asked| asked.contains(&meant::as_asked(n))));
    if gone.is_empty() {
        return nothing_to_clear(cx);
    }
    for n in &gone {
        cx.store.delete(&n.id);
    }
    let data = json!({"deleted": gone.len(), "left": (!left.is_empty()).then_some(left.len())});
    Reply::done(cx.messages.plural("deleted_all", gone.len() as i64, &[])).with_data(data::known(data))
}

/// There are no notes, or none any more that the user was asked about.
fn nothing_to_clear(cx: &Cx) -> Reply {
    let notes = cx.store.all(Some(EntryKind::Note));
    if !notes.is_empty() {
        return Reply::failed(cx.msg("not_found", &[])).with_error("not_found", meant::offer("notes", &notes, choice));
    }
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
    found.map_err(|fitting| {
        Box::new(match fitting.is_empty() {
            true => Reply::failed(cx.msg("not_found", &[])).with_error("not_found", meant::offer("notes", &notes, choice)),
            false => Reply::failed(cx.lang.messages.get("action_unclear", &[])).with_error("ambiguous", meant::offer("choices", &fitting, choice)),
        })
    })
}

fn choice(note: &Entry) -> Value {
    json!({"text": meant::beginning(&note.title)})
}
