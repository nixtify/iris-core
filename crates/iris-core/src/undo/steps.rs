//! Steps: everything one request of the user changed, so "take that back" means the whole request and not only the last
//! of its changes. A sentence is one step, and so is a turn of the agent with all of its tool calls.

use super::{Journal, Trace};
use crate::entry::Entry;
use crate::sequence::Moved;
use crate::store::Touched;
use serde_json::Value;

/// One request. A later one is greater.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct StepId(u64);

/// What a request changed so far.
pub(crate) struct Step {
    id: StepId,
    /// When its last change was made.
    at: i64,
    pub journal: Journal,
    /// Settings of the phone, as tokens for `Host::restore`, oldest first.
    pub restore: Vec<String>,
    /// What it did that nobody can take back ([`super::lasting`]).
    pub lasting: Vec<Value>,
}

/// The steps that can still be taken back; the one that changed something last stands last.
#[derive(Default)]
pub(crate) struct Steps {
    kept: Vec<Step>,
    begun: u64,
    /// Counts the changes, so that it can be told which of two came later.
    changes: u64,
    /// Whose change was the last one, or who took something back last.
    last: Option<StepId>,
}

impl Steps {
    pub fn begin(&mut self) -> StepId {
        self.begun += 1;
        StepId(self.begun)
    }

    /// Whether a request that began after `step` has changed or taken back something.
    pub fn overtaken(&self, step: StepId) -> bool {
        self.last.is_some_and(|last| last > step)
    }

    /// Adds a change made at `now_ms` to what `step` did before.
    pub fn add(&mut self, step: StepId, now_ms: i64, touched: Vec<Touched>, restore: Vec<String>, lasting: Vec<Value>) {
        if touched.is_empty() && restore.is_empty() && lasting.is_empty() {
            return;
        }
        self.last = Some(step);
        self.changes += 1;
        let mut changed = match self.kept.iter().position(|s| s.id == step) {
            Some(at) => self.kept.remove(at),
            None => Step { id: step, at: now_ms, journal: Vec::new(), restore: Vec::new(), lasting: Vec::new() },
        };
        changed.at = now_ms;
        changed.restore.extend(restore);
        changed.lasting.extend(lasting);
        for t in touched {
            note(&mut changed.journal, t, now_ms, self.changes);
        }
        if !changed.journal.is_empty() || !changed.restore.is_empty() || !changed.lasting.is_empty() {
            self.kept.push(changed);
        }
    }

    /// Forgets the steps whose last change is longer ago than `ttl_ms`.
    pub fn forget(&mut self, now_ms: i64, ttl_ms: i64) {
        self.kept.retain(|s| now_ms - s.at <= ttl_ms);
    }

    /// The step to take back: the one that changed something last, but never `own`, the request that asks for it.
    pub fn latest(&self, own: Option<StepId>) -> Option<&Step> {
        self.kept.iter().rev().find(|s| Some(s.id) != own)
    }

    /// An entry of `step` that another step has changed since. Putting it back would take that change along.
    pub fn changed_since<'a>(&self, step: &'a Step) -> Option<&'a Entry> {
        let later = |t: &Trace| self.kept.iter().filter(|s| s.id != step.id).flat_map(|s| &s.journal).any(|o| o.id == t.id && o.last > t.last);
        step.journal.iter().find(|t| later(t)).and_then(|t| t.before.as_ref().or(t.after.as_ref()))
    }

    /// Whether `step` did something that nobody can take back.
    pub fn is_lasting(&self, step: StepId) -> bool {
        self.kept.iter().any(|s| s.id == step && !s.lasting.is_empty())
    }

    /// Hands out `step` because `by` takes it back.
    pub fn take(&mut self, step: StepId, by: StepId) -> Option<Step> {
        self.last = Some(by);
        let at = self.kept.iter().position(|s| s.id == step)?;
        Some(self.kept.remove(at))
    }
}

impl Step {
    pub fn id(&self) -> StepId {
        self.id
    }
}

/// Adds one change of an entry to the journal of its step. An entry changed twice goes back to how it was before the
/// first change; one that was made and removed again leaves nothing to take back.
fn note(journal: &mut Journal, t: Touched, now_ms: i64, change: u64) {
    let Some(at) = journal.iter().position(|known| known.id == t.id) else {
        return journal.push(Trace { id: t.id, before: t.before, after: t.after, since_ms: now_ms, last: change, moved: false });
    };
    let known = &mut journal[at];
    known.moved |= went_on(known.after.as_ref(), t.before, now_ms);
    known.after = t.after;
    known.last = change;
    if known.before.is_none() && known.after.is_none() {
        journal.remove(at);
    }
}

/// Whether a timer sequence went on by itself between two changes of one step: `left` as the first left it, `found` as
/// the second found it at `now_ms`.
fn went_on(left: Option<&Entry>, found: Option<Entry>, now_ms: i64) -> bool {
    let at = |entry: &Entry| entry.sequence.as_ref().map(|s| s.at);
    match (left, found) {
        (Some(left), Some(mut found)) if left.sequence.is_some() => found.catch_up(now_ms) == Moved::Ended || at(left) != at(&found),
        _ => false,
    }
}
