//! What taking a change back did, as data for a language model: which entries, and what had been done to them.

use crate::entry::{Entry, EntryKind};
use crate::store::Store;
use serde_json::{json, Value};

/// Entries as they were before a turn changed them.
pub(crate) type Journal = Vec<(String, Option<Entry>)>;

/// How many entries are named, and how much of each title: emptying a long list is one change.
const NAMED_MAX: usize = 10;
const TITLE_CHARS: usize = 80;

/// The changes in `journal`, seen before they are taken back: `undone` names the entries with what had been done to
/// them (`created`, `deleted`, `changed`), `more` counts those not named. `phone_settings`: a setting of the phone was
/// part of the change.
pub(crate) fn data(journal: &Journal, store: &dyn Store, phone_settings: bool) -> Value {
    let changes: Vec<Value> = journal
        .iter()
        .filter_map(|(id, before)| {
            let now = store.get(id);
            let was = match (before, &now) {
                (None, Some(_)) => "created",
                (Some(_), None) => "deleted",
                (Some(before), Some(now)) if before != now => "changed",
                // written as it was, or gone since on its own (a timer that rang)
                _ => return None,
            };
            let entry = before.as_ref().or(now.as_ref())?;
            let title: String = entry.title.chars().take(TITLE_CHARS).collect();
            Some(json!({"kind": kind(entry.kind), "title": title, "was": was}))
        })
        .collect();
    let more = changes.len().saturating_sub(NAMED_MAX);
    let mut data = json!({"undone": changes.into_iter().take(NAMED_MAX).collect::<Vec<_>>()});
    if more > 0 {
        data["more"] = json!(more);
    }
    if phone_settings {
        data["phone_settings"] = json!(true);
    }
    data
}

fn kind(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Reminder => "reminder",
        EntryKind::Timer => "timer",
        EntryKind::Note => "note",
        EntryKind::ListItem => "list_item",
    }
}
