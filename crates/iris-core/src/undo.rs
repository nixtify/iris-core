//! What taking a change back did, as data for a language model: which entries, what had been done to them, and whether
//! those that are back will ring.

use crate::entry::{Entry, EntryKind};
use crate::ring::Ring;
use crate::store::Store;
use serde_json::{json, Value};

/// Entries as they were before a turn changed them.
pub(crate) type Journal = Vec<(String, Option<Entry>)>;

/// How many entries are named, and how much of each title: emptying a long list is one change.
const NAMED_MAX: usize = 10;
const TITLE_CHARS: usize = 80;

/// One entry a turn changed: its id, and `kind`, `title` and `was` (`created`, `deleted`, `changed`) for the model.
pub(crate) struct Change {
    id: String,
    fact: Value,
}

/// The changes in `journal`, looked at before they are taken back.
pub(crate) fn changes(journal: &Journal, store: &dyn Store) -> Vec<Change> {
    journal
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
            Some(Change { id: id.clone(), fact: json!({"kind": kind(entry.kind), "title": title, "was": was}) })
        })
        .collect()
}

/// `undone` names the entries of `changes`, `more` counts those not named. `rings`: what became of the alerts of those
/// that are back, by id. An entry that will not ring is named before the others, so a long list does not hide it.
/// `phone_settings`: a setting of the phone was part of the change.
pub(crate) fn data(changes: Vec<Change>, rings: &[(String, Ring)], phone_settings: bool) -> Value {
    let (mut undone, mut audible) = (Vec::new(), Vec::new());
    for Change { id, mut fact } in changes {
        let ring = rings.iter().find(|(i, _)| *i == id).map(|(_, ring)| ring);
        if let (Some(ring), Some(fields)) = (ring, fact.as_object_mut()) {
            fields.extend(ring.facts().as_object().cloned().unwrap_or_default());
        }
        if matches!(ring, Some(Ring::Silent(_))) { undone.push(fact) } else { audible.push(fact) }
    }
    undone.append(&mut audible);
    let more = undone.len().saturating_sub(NAMED_MAX);
    undone.truncate(NAMED_MAX);
    let mut data = json!({"undone": undone});
    if more > 0 {
        data["more"] = json!(more);
    }
    if phone_settings {
        data["phone_settings"] = json!(true);
    }
    data
}

/// What the user is told about the entries that are back: the worst of `rings`.
pub(crate) fn worst(rings: &[(String, Ring)]) -> &Ring {
    let rank = |ring: &Ring| match ring {
        Ring::OnTime => 0,
        Ring::MayBeLate => 1,
        Ring::Silent(_) => 2,
    };
    rings.iter().map(|(_, ring)| ring).max_by_key(|ring| rank(ring)).unwrap_or(&Ring::OnTime)
}

fn kind(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Reminder => "reminder",
        EntryKind::Timer => "timer",
        EntryKind::Note => "note",
        EntryKind::ListItem => "list_item",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::HostError;
    use crate::store::MemoryStore;

    #[test]
    fn an_entry_that_stays_silent_is_named_even_in_a_long_list() {
        let entry = |i: usize| Entry::new(format!("e{i}"), EntryKind::Reminder, format!("Ding {i}"), 0, "Europe/Berlin");
        let journal: Journal = (1..=12).map(|i| (format!("e{i}"), Some(entry(i)))).collect();
        let changes = changes(&journal, &MemoryStore::new());
        let rings = [("e3".to_string(), Ring::MayBeLate), ("e12".to_string(), Ring::Silent(HostError::Denied))];
        assert_eq!(worst(&rings), &rings[1].1);
        let data = data(changes, &rings, false);
        let named = data["undone"].as_array().unwrap();
        assert_eq!((named.len(), &data["more"]), (NAMED_MAX, &json!(2)));
        assert_eq!(named[0], json!({"kind": "reminder", "title": "Ding 12", "was": "deleted", "will_ring": false, "permission": "own_notifications"}));
        assert_eq!((&named[1]["title"], &named[3]["may_ring_late"]), (&json!("Ding 1"), &json!(true)));
    }

    #[test]
    fn nothing_that_rings_is_nothing_to_tell() {
        assert_eq!(worst(&[]), &Ring::OnTime);
    }
}
