//! What taking a change back did, as data for a language model: which entries, what had been done to them, and whether
//! those that are back will ring.

use crate::entry::{Entry, EntryKind};
use crate::ring::Ring;
use crate::sequence::Moved;
use crate::store::Store;
use serde_json::{json, Value};
use std::collections::BTreeSet;

mod steps;

pub use steps::StepId;
pub(crate) use steps::Steps;

/// An entry as it is to be put back, by its id. `None`: there was none.
pub(crate) type Earlier = (String, Option<Entry>);

/// The entries a step changed.
pub(crate) type Journal = Vec<Trace>;

/// What a step did to one entry, all of its changes together. `None`: it was not there.
pub(crate) struct Trace {
    id: String,
    /// As it was before the first change, made at `since_ms`.
    before: Option<Entry>,
    /// As the last change left it.
    after: Option<Entry>,
    since_ms: i64,
    /// The number of the last change.
    last: u64,
    /// A timer sequence that went on by itself between two of the changes: no moment is left to go back to.
    moved: bool,
    /// The step made it, and somebody else changed it before the step did again. Taking it back would delete that along.
    others: bool,
}

/// How many entries are named, and how much of each title: emptying a long list is one change.
const NAMED_MAX: usize = 10;
const TITLE_CHARS: usize = 80;

/// One entry a step changed: its id, and `kind`, `title` and `was` (`created`, `deleted`, `changed`) for the model.
pub(crate) struct Change {
    id: String,
    fact: Value,
}

/// The changes in `journal`, looked at before they are taken back.
pub(crate) fn changes(journal: &Journal, store: &dyn Store) -> Vec<Change> {
    journal
        .iter()
        .filter_map(|Trace { id, before, .. }| {
            let now = store.get(id);
            let was = match (before, &now) {
                (None, Some(_)) => "created",
                (Some(_), None) => "deleted",
                (Some(before), Some(now)) if before != now => "changed",
                // written as it was, or gone since on its own (a timer that rang)
                _ => return None,
            };
            let entry = before.as_ref().or(now.as_ref())?;
            Some(Change { id: id.clone(), fact: json!({"kind": kind(entry.kind), "title": title(entry), "was": was}) })
        })
        .collect()
}

/// An action that nobody can take back, for the model: its id as `did`, beside what tells it from others.
pub(crate) fn lasting(action: &str, facts: Value) -> Value {
    let mut fact = json!({"did": action});
    for (name, value) in facts.as_object().into_iter().flatten().filter(|(_, value)| !value.is_null()) {
        fact[name] = value.as_str().map_or_else(|| value.clone(), |text| cut(text).into());
    }
    fact
}

/// What a step has changed outside of the workspace, for when it cannot be taken back any more: the entries, the settings
/// of the phone, and what never had a way back. A last `{"more": n}` counts those that are not named.
pub(crate) fn outside(changes: Vec<Change>, phone_settings: bool, lasting: &[Value]) -> Vec<Value> {
    let (entries, others) = one_of_each_first(changes.into_iter().map(|change| change.fact).collect());
    let (actions, further) = one_of_each_first(lasting.to_vec());
    let settings = phone_settings.then(|| json!({"kind": "phone_settings"}));
    let more = (others + further > 0).then(|| json!({"more": others + further}));
    entries.into_iter().chain(settings).chain(actions).chain(more).collect()
}

/// The facts to name, and how many are left out. One of each sort comes first, so that a long list hides none.
fn one_of_each_first(facts: Vec<Value>) -> (Vec<Value>, usize) {
    let sort = |fact: &Value| ["did", "kind", "was"].map(|name| fact[name].as_str().map(str::to_string));
    let mut seen = BTreeSet::new();
    let (mut named, others): (Vec<Value>, Vec<Value>) = facts.into_iter().partition(|fact| seen.insert(sort(fact)));
    named.extend(others);
    let more = named.len().saturating_sub(NAMED_MAX);
    named.truncate(NAMED_MAX);
    (named, more)
}

/// Why an entry cannot go back.
pub(crate) enum Blocked {
    /// Somebody else has changed or deleted it since: the person in the app, or the phone when it rang.
    Changed(Box<Entry>),
    /// A timer sequence that has gone on.
    MovedOn(Box<Entry>),
}

/// The entries of `journal` as they are to be put back at `now_ms`; `None`: there was none. When one of them cannot go
/// back, nothing is put back.
pub(crate) fn earlier(journal: &Journal, store: &dyn Store, now_ms: i64) -> Result<Vec<Earlier>, Blocked> {
    let back = |t: &Trace| match &t.before {
        Some(before) if before.sequence.is_some() => {
            let entry = if t.moved { None } else { sequence_back(before.clone(), t.after.as_ref(), store.get(&t.id), t.since_ms, now_ms) };
            let entry = entry.ok_or_else(|| Blocked::MovedOn(Box::new(before.clone())))?;
            Ok((t.id.clone(), Some(entry)))
        }
        before => match changed_by_others(t, store.get(&t.id)) {
            Some(entry) => Err(Blocked::Changed(Box::new(entry))),
            None => Ok((t.id.clone(), before.clone())),
        },
    };
    journal.iter().map(back).collect()
}

/// The entry, when it is no longer as the step has left it. Putting it back would take that change along. One that the
/// step made and that is gone by now needs nothing.
fn changed_by_others(t: &Trace, now: Option<Entry>) -> Option<Entry> {
    if t.others && now.is_some() {
        return now;
    }
    // a sequence that the step made goes on by itself
    let runs_on = t.after.as_ref().is_some_and(|after| after.sequence.is_some());
    if runs_on || now == t.after || now.is_none() && t.before.is_none() {
        return None;
    }
    now.or_else(|| t.after.clone())
}

/// A timer sequence goes on by itself, so the time it had when it was changed may have passed by now. A change to it is
/// taken back only while it still stands at the step the change left it at (`None` otherwise); its clock then goes on
/// from now with what was left of the step. An extension alone is taken off again, as long as the step is not over
/// without it. A cancelled sequence (`after` is `None`) has not moved: it always comes back.
fn sequence_back(mut before: Entry, after: Option<&Entry>, stored: Option<Entry>, acted_ms: i64, now_ms: i64) -> Option<Entry> {
    let at = |entry: &Entry| entry.sequence.as_ref().map(|s| s.at);
    before.catch_up(acted_ms);
    let mut stands = None;
    if let Some(after) = after {
        let mut now = stored?;
        if now.catch_up(now_ms) == Moved::Ended || now.waits() || at(&now) != at(after) {
            return None;
        }
        stands = now.due_at;
    }
    let runs = |entry: &Entry| entry.remaining_ms == 0 && !entry.waits();
    if !runs(&before) {
        return Some(before);
    }
    if let Some(after) = after.filter(|after| runs(after) && at(after) == at(&before)) {
        // off what stands now: a pause that was taken back before this has moved the end of the step
        before.due_at = Some(stands? - (after.due_at? - before.due_at?));
        return before.due_at.is_some_and(|due| due > now_ms).then_some(before);
    }
    before.due_at = Some(now_ms + before.left_ms(acted_ms).max(1));
    Some(before)
}

/// The entry that kept a change from being taken back, for the model.
pub(crate) fn in_the_way(entry: &Entry) -> Value {
    json!({"kind": kind(entry.kind), "title": title(entry)})
}

fn title(entry: &Entry) -> String {
    cut(&entry.title)
}

fn cut(text: &str) -> String {
    text.chars().take(TITLE_CHARS).collect()
}

/// `undone` names the entries of `changes`, `more` counts those not named. `rings`: what became of the alerts of those
/// that are back, by id. An entry that will not ring is named before the others, so a long list does not hide it.
/// `elsewhere` is what the workspace has taken back. `phone_settings`: a setting of the phone was part of the change.
pub(crate) fn data(changes: Vec<Change>, elsewhere: Vec<Value>, rings: &[(String, Ring)], phone_settings: bool) -> Value {
    let (mut undone, mut audible) = (Vec::new(), Vec::new());
    for Change { id, mut fact } in changes {
        let ring = rings.iter().find(|(i, _)| *i == id).map(|(_, ring)| ring);
        if let (Some(ring), Some(fields)) = (ring, fact.as_object_mut()) {
            fields.extend(ring.facts().as_object().cloned().unwrap_or_default());
        }
        if matches!(ring, Some(Ring::Silent(_))) { undone.push(fact) } else { audible.push(fact) }
    }
    undone.append(&mut audible);
    undone.extend(elsewhere);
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
        let journal: Journal = (1..=12).map(|i| Trace { id: format!("e{i}"), before: Some(entry(i)), after: None, since_ms: 0, last: 1, moved: false, others: false }).collect();
        let changes = changes(&journal, &MemoryStore::new());
        let rings = [("e3".to_string(), Ring::MayBeLate), ("e12".to_string(), Ring::Silent(HostError::Denied))];
        assert_eq!(worst(&rings), &rings[1].1);
        let data = data(changes, Vec::new(), &rings, false);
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
