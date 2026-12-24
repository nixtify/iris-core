//! One request is one step, and "undo" takes back a whole step.

use super::Engine;
use crate::entry::{Entry, EntryKind};
use crate::lang::LangPack;
use crate::reply::Reply;
use crate::ring::{self, Ring};
use crate::store::Touched;
use crate::undo::{self, Blocked, StepId};
use serde_json::{json, Map, Value};

impl Engine {
    /// Begins a request that carries out several actions, such as a turn of the agent. One that changes nothing needs
    /// no end.
    pub fn begin_step(&mut self) -> StepId {
        self.steps.begin()
    }

    /// The step in which a request goes on that waited for the user: `step`, its own, so that everything it did is taken
    /// back together. When a later request has changed or taken back something in the meantime, it is `or`: "undo" then
    /// means what happened last, and not something from before that.
    pub fn go_on(&self, step: StepId, or: StepId) -> StepId {
        if self.steps.overtaken(step) { or } else { step }
    }

    /// Carries out `work` as a part of `step`.
    pub fn within<T>(&mut self, step: StepId, work: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.step.replace(step);
        let done = work(self);
        self.step = outer;
        done
    }

    /// The host has carried out one of its own actions as a part of `step`, and gives no way to take it back. `args` are
    /// those of the call.
    pub fn did(&mut self, step: StepId, action: &str, args: &Map<String, Value>) {
        let now_ms = self.host.now_ms();
        self.steps.add(step, now_ms, Vec::new(), Vec::new(), vec![undo::lasting(action, Value::Object(args.clone()))]);
    }

    /// Takes back the latest step, all of it or nothing. What nobody can take back stays and is named; when the step did
    /// nothing else, nothing changes: an older step is never taken in its place. The request that asks for it is not
    /// meant, whatever it has changed itself by then.
    pub(super) fn take_back(&mut self, lang: &LangPack, now_ms: i64) -> Reply {
        self.steps.forget(now_ms, self.undo_ttl_ms);
        let nothing = || Reply::done(lang.messages.get("nothing_to_undo", &[])).with_error("nothing_to_undo", json!({}));
        let Some(step) = self.steps.latest(self.step) else {
            return nothing();
        };
        let changed = |entry: &Entry| Reply::failed(lang.messages.get("undo_changed_since", &[])).with_error("changed_since", undo::in_the_way(entry));
        if let Some(entry) = self.steps.changed_since(step) {
            return changed(entry);
        }
        let earlier = match undo::earlier(&step.journal, self.store.as_ref(), now_ms) {
            Ok(entries) => entries,
            Err(Blocked::Changed(entry)) => return changed(&entry),
            Err(Blocked::MovedOn(entry)) => return Reply::failed(lang.messages.get("undo_moved_on", &[])).with_error("moved_on", undo::in_the_way(&entry)),
        };
        let changes = undo::changes(&step.journal, self.store.as_ref());
        if changes.is_empty() && step.restore.is_empty() {
            if step.lasting.is_empty() {
                // a timer that was set has rung and is gone
                return nothing();
            }
            let what = lasting_words(lang, &step.lasting);
            return Reply::failed(lang.messages.get("cannot_undo", &[("what", &what)])).with_error("cannot_undo", json!({"not_undone": step.lasting}));
        }
        let id = step.id();
        let by = self.step.unwrap_or_else(|| self.steps.begin());
        let (restore, lasting) = self.steps.take(id, by).map(|step| (step.restore, step.lasting)).unwrap_or_default();
        let mut rings = Vec::new();
        let mut restored = true;
        for token in restore.iter().rev() {
            restored &= self.host.restore(token).is_ok();
        }
        for (id, before) in earlier.into_iter().rev() {
            rings.extend(self.put_back(&id, before).map(|ring| (id, ring)));
        }
        let mut data = undo::data(changes, &rings, !restore.is_empty());
        if !lasting.is_empty() {
            data["not_undone"] = json!(lasting);
        }
        let told = |key: &str| undo::worst(&rings).told(lang.messages.get(key, &[]), |key| lang.messages.get(key, &[]));
        if !restored {
            // the entries are back as they were, the phone's setting is not
            return Reply::failed(told("undo_failed")).with_error("setting_not_restored", data);
        }
        let mut text = told("undone");
        if !lasting.is_empty() {
            text = format!("{text} {}", lang.messages.get("undone_except", &[("what", &lasting_words(lang, &lasting))]));
        }
        Reply::done(text).with_data(data)
    }

    /// Makes the entry `id` what it was `before` (`None`: it was not there), and what has become of its alert if it has one.
    fn put_back(&self, id: &str, before: Option<Entry>) -> Option<Ring> {
        self.host.unschedule(id);
        let Some(entry) = before else {
            self.store.delete(id);
            return None;
        };
        let rings = entry.pending && entry.due_at.is_some() && matches!(entry.kind, EntryKind::Reminder | EntryKind::Timer);
        let ring = rings.then(|| ring::plan(self.host.as_ref(), &entry));
        self.store.put(entry);
        ring
    }

    /// Makes all entries what they were in `before`, as a step of its own that can be taken back. `failed` is a step that did
    /// not come out: what it changed is no change.
    pub(super) fn go_back_to(&mut self, before: &[Entry], taken: &[Entry], failed: StepId) -> StepId {
        let again = self.steps.begin();
        self.steps.take(failed, again);
        let of = |all: &[Entry], id: &str| all.iter().find(|e| e.id == id).cloned();
        let now = self.store.all(None);
        for entry in now.iter().filter(|e| of(before, &e.id).is_none()) {
            self.put_back(&entry.id, None);
        }
        for entry in before.iter().filter(|e| of(&now, &e.id).as_ref() != Some(*e)) {
            self.put_back(&entry.id, Some(entry.clone()));
        }
        let ids = before.iter().chain(taken).map(|e| e.id.as_str()).collect::<std::collections::BTreeSet<_>>();
        let touched = ids.into_iter().map(|id| Touched { id: id.to_string(), before: of(taken, id), after: of(before, id) }).filter(|t| t.before != t.after).collect();
        self.steps.add(again, self.host.now_ms(), touched, Vec::new(), Vec::new());
        again
    }
}

/// What cannot be taken back, in the words of the language: "der Wecker, der Anruf".
pub(super) fn lasting_words(lang: &LangPack, lasting: &[Value]) -> String {
    let mut words: Vec<String> = Vec::new();
    for fact in lasting {
        let action = fact["did"].as_str().unwrap_or_default();
        let family = action.split('.').next().unwrap_or_default();
        // what an action takes away has words of its own: "der Wecker" stays when it was set, not when it was turned off
        let word = [action, family].iter().find_map(|key| lang.messages.find(&format!("lasting.{key}")));
        let word = word.unwrap_or_else(|| lang.messages.get("lasting.other", &[]));
        if !words.contains(&word) {
            words.push(word);
        }
    }
    words.join(", ")
}
