//! One request is one step, and "undo" takes back a whole step.

use super::Engine;
use crate::entry::EntryKind;
use crate::lang::LangPack;
use crate::reply::Reply;
use crate::ring;
use crate::undo::{self, StepId};
use serde_json::json;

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

    /// Takes back the latest step, all of it or nothing. The request that asks for it is not meant, whatever it has
    /// changed itself by then.
    pub(super) fn take_back(&mut self, lang: &LangPack, now_ms: i64) -> Reply {
        self.steps.forget(now_ms, self.undo_ttl_ms);
        let Some(step) = self.steps.latest(self.step) else {
            return Reply::done(lang.messages.get("nothing_to_undo", &[])).with_error("nothing_to_undo", json!({}));
        };
        if let Some(entry) = self.steps.changed_since(step) {
            return Reply::failed(lang.messages.get("undo_failed", &[])).with_error("changed_since", undo::in_the_way(entry));
        }
        let earlier = match undo::earlier(&step.journal, self.store.as_ref(), now_ms) {
            Ok(entries) => entries,
            Err(entry) => return Reply::failed(lang.messages.get("undo_moved_on", &[])).with_error("moved_on", undo::in_the_way(&entry)),
        };
        let changes = undo::changes(&step.journal, self.store.as_ref());
        let id = step.id();
        let by = self.step.unwrap_or_else(|| self.steps.begin());
        let restore = self.steps.take(id, by).map(|step| step.restore).unwrap_or_default();
        let mut rings = Vec::new();
        let mut restored = true;
        for token in restore.iter().rev() {
            restored &= self.host.restore(token).is_ok();
        }
        for (id, before) in earlier.into_iter().rev() {
            self.host.unschedule(&id);
            match before {
                Some(entry) => {
                    if entry.pending && entry.due_at.is_some() && matches!(entry.kind, EntryKind::Reminder | EntryKind::Timer) {
                        rings.push((id, ring::plan(self.host.as_ref(), &entry)));
                    }
                    self.store.put(entry);
                }
                None => {
                    self.store.delete(&id);
                }
            }
        }
        let data = undo::data(changes, &rings, !restore.is_empty());
        let told = |key: &str| undo::worst(&rings).told(lang.messages.get(key, &[]), |key| lang.messages.get(key, &[]));
        if restored {
            Reply::done(told("undone")).with_data(data)
        } else {
            // the entries are back as they were, the phone's setting is not
            Reply::failed(told("undo_failed")).with_error("setting_not_restored", data)
        }
    }
}
