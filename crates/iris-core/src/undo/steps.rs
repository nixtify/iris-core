//! Steps: everything one request of the user changed, so "take that back" means the whole request and not only the last
//! of its changes. A sentence is one step, and so is a turn of the agent with all of its tool calls.

use super::{Journal, Trace};
use crate::entry::Entry;
use crate::sequence::Moved;
use crate::store::Touched;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// How many steps are kept; the workspace knows older ones itself.
const KEPT_MAX: usize = 100;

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
    /// Its step in the workspace, once there is one.
    pub workspace: Option<String>,
    /// Whether it has changed something in the workspace. Otherwise its step there only says what it did elsewhere.
    pub wrote: bool,
    /// Whether the workspace knows what it did elsewhere, for after a restart.
    recorded: bool,
    /// What its step in the workspace says about that.
    pub told: Vec<Value>,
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
    /// The steps of the workspace that are still collecting changes, by the request they belong to.
    open: BTreeMap<StepId, String>,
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

    /// Whether nothing more can be added to `step`: a request that began after it has changed or taken back something, or
    /// its step in the workspace has ended.
    pub fn is_over(&self, step: StepId) -> bool {
        self.overtaken(step) || !self.open.contains_key(&step) && self.kept.iter().any(|s| s.id == step && s.workspace.is_some())
    }

    /// The step of the workspace that `step` writes to.
    pub fn open(&self, step: StepId) -> Option<&str> {
        self.open.get(&step).map(String::as_str)
    }

    /// The request that has the step `id` of the workspace open.
    pub fn of(&self, id: &str) -> Option<StepId> {
        self.open.iter().find(|(_, open)| *open == id).map(|(step, _)| *step)
    }

    /// The steps that have to be ended in the workspace, or told to it.
    pub fn unsettled(&self) -> Vec<StepId> {
        let untold = self.kept.iter().filter(|s| !s.recorded).map(|s| s.id);
        self.open.keys().copied().chain(untold).collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// `step` writes to the workspace's step `id` from now on.
    pub fn opened(&mut self, step: StepId, id: String) {
        self.open.insert(step, id);
    }

    pub fn closed(&mut self, step: StepId) {
        self.open.remove(&step);
    }

    pub fn get(&self, step: StepId) -> Option<&Step> {
        self.kept.iter().find(|s| s.id == step)
    }

    /// `step` has changed something in the workspace at `now_ms`, in its step `id` there.
    pub fn wrote(&mut self, step: StepId, now_ms: i64, id: String) {
        let changed = self.changed(step, now_ms);
        changed.workspace = Some(id);
        changed.wrote = true;
    }

    /// The workspace knows now what `step` did elsewhere: `told`, in its step `id` there. `None`: there is nothing new to
    /// know, or no way to tell. A step of which nothing is left is forgotten.
    pub fn recorded(&mut self, step: StepId, told: Option<(String, Vec<Value>)>) {
        let Some(at) = self.kept.iter().position(|s| s.id == step) else { return };
        let known = &mut self.kept[at];
        known.recorded = true;
        if let Some((id, told)) = told {
            known.workspace = Some(id);
            known.told = told;
        }
        if known.is_empty() {
            self.kept.remove(at);
        }
    }

    /// The step, which now is the one that changed something last.
    fn changed(&mut self, step: StepId, now_ms: i64) -> &mut Step {
        self.last = Some(step);
        self.changes += 1;
        let mut changed = match self.kept.iter().position(|s| s.id == step) {
            Some(at) => self.kept.remove(at),
            None => Step { id: step, at: now_ms, journal: Vec::new(), restore: Vec::new(), lasting: Vec::new(), workspace: None, wrote: false, recorded: true, told: Vec::new() },
        };
        changed.at = now_ms;
        changed.recorded = false;
        if self.kept.len() >= KEPT_MAX {
            self.kept.remove(0);
        }
        self.kept.push(changed);
        self.kept.last_mut().expect("just added")
    }

    /// Adds a change made at `now_ms` to what `step` did before. When nothing is left of the step after it, it is
    /// forgotten, but not before the workspace knows that too, if it was told ([`Steps::recorded`]).
    pub fn add(&mut self, step: StepId, now_ms: i64, touched: Vec<Touched>, restore: Vec<String>, lasting: Vec<Value>) {
        if touched.is_empty() && restore.is_empty() && lasting.is_empty() {
            return;
        }
        let change = self.changes + 1;
        let changed = self.changed(step, now_ms);
        changed.restore.extend(restore);
        changed.lasting.extend(lasting);
        for t in touched {
            note(&mut changed.journal, t, now_ms, change);
        }
        if changed.is_empty() && changed.told.is_empty() {
            self.kept.pop();
        }
    }

    /// The step to take back: the one that changed something last, at `since_ms` or later, but never `own`, the request
    /// that asks for it.
    pub fn latest(&self, since_ms: i64, own: Option<StepId>) -> Option<&Step> {
        self.kept.iter().rev().find(|s| Some(s.id) != own && s.at >= since_ms)
    }

    /// The workspace has taken its part of `step` back without being asked by the engine, or does not reach it any more.
    /// What the step did elsewhere is still there, and the workspace has to be told again.
    pub fn lost_workspace(&mut self, step: StepId) {
        self.open.remove(&step);
        if let Some(at) = self.kept.iter().position(|s| s.id == step) {
            self.kept[at].workspace = None;
            self.kept[at].wrote = false;
            self.kept[at].recorded = false;
            self.kept[at].told.clear();
            if self.kept[at].is_empty() {
                self.kept.remove(at);
            }
        }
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
        self.open.remove(&step);
        let at = self.kept.iter().position(|s| s.id == step)?;
        Some(self.kept.remove(at))
    }
}

impl Step {
    pub fn id(&self) -> StepId {
        self.id
    }

    pub fn is_recorded(&self) -> bool {
        self.recorded
    }

    fn is_empty(&self) -> bool {
        self.journal.is_empty() && self.restore.is_empty() && self.lasting.is_empty() && !self.wrote
    }

    /// Whether what it changed outside of the workspace can still be taken back.
    pub fn is_fresh(&self, now_ms: i64, ttl_ms: i64) -> bool {
        now_ms - self.at <= ttl_ms
    }
}

/// Adds one change of an entry to the journal of its step. An entry changed twice goes back to how it was before the
/// first change; one that was made and removed again leaves nothing to take back. What somebody else changed in between
/// stays: the person in the app, or the phone when it rang.
fn note(journal: &mut Journal, t: Touched, now_ms: i64, change: u64) {
    let Some(at) = journal.iter().position(|known| known.id == t.id) else {
        return journal.push(Trace { id: t.id, before: t.before, after: t.after, since_ms: now_ms, last: change, moved: false, others: false });
    };
    let known = &mut journal[at];
    match (&mut known.before, &known.after, &t.before) {
        (Some(before), Some(left), Some(found)) => {
            if keep_theirs(before, left, found) {
                known.since_ms = now_ms;
            }
        }
        // a sequence that the step made goes on by itself
        (None, Some(left), Some(found)) => known.others |= left.title != found.title || left.sequence.is_none() && left != found,
        _ => {}
    }
    known.moved |= went_on(known.after.as_ref(), t.before, now_ms);
    known.after = t.after;
    known.last = change;
    if known.before.is_none() && known.after.is_none() {
        journal.remove(at);
    }
}

/// Takes over into `before` what is not as the step had `left` it when it `found` the entry again. True when that is the
/// time.
fn keep_theirs(before: &mut Entry, left: &Entry, found: &Entry) -> bool {
    if left.title != found.title {
        before.title.clone_from(&found.title);
    }
    if left.collection != found.collection {
        before.collection.clone_from(&found.collection);
    }
    let time = |e: &Entry| (e.due_at, e.zone.clone(), e.repeat.clone(), e.remaining_ms, e.duration_ms, e.pending);
    let theirs = time(left) != time(found);
    if theirs {
        (before.due_at, before.zone, before.repeat, before.remaining_ms, before.duration_ms, before.pending) = time(found);
    }
    theirs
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
