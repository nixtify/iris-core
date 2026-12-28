//! One request is one step, and "undo" takes back a whole step: the entries and settings it changed, and what it wrote in
//! the workspace.

use super::Engine;
use crate::entry::{Entry, EntryKind};
use crate::host::Capability;
use crate::lang::LangPack;
use crate::reply::Reply;
use crate::ring::{self, Ring};
use crate::steps::{Refused, StepStore, TakenBack};
use crate::store::Touched;
use crate::undo::{self, Blocked, StepId};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::sync::Arc;

impl Engine {
    /// The core's own notes and lists are there from now on. "Undo" reaches back to what the agent did there since
    /// `began_ms`, unless [`Engine::conversation_began`] says otherwise.
    pub fn set_workspace(&mut self, store: Arc<dyn StepStore>, began_ms: i64) {
        self.workspace = Some(store);
        self.began_ms = began_ms;
    }

    /// The host shows what a request has built in a draft and asks about it. From now on a request that carries out several
    /// actions ([`Engine::within`]) does larger changes of the workspace in one. Whoever runs such a request then has to end
    /// the draft: with a question to the user, or by giving it up.
    pub fn set_previews(&mut self, on: bool) {
        self.previews = on;
    }

    /// The running conversation began at `at_ms`: "undo" does not reach back further.
    pub fn conversation_began(&mut self, at_ms: i64) {
        self.began_ms = at_ms;
    }

    /// Whether what `capability` stands for is there right now.
    pub(super) fn has(&self, capability: Capability) -> bool {
        match capability {
            Capability::Workspace => self.workspace.is_some(),
            Capability::Preview => self.previews && self.workspace.is_some(),
            of_the_phone => self.host.has(of_the_phone),
        }
    }

    /// Forgets every step, as a restart of the app does.
    pub fn forget_steps(&mut self) {
        self.steps = Default::default();
    }

    /// Begins a request that carries out several actions, such as a turn of the agent. Every such request ends with
    /// [`Engine::settle`].
    pub fn begin_step(&mut self) -> StepId {
        self.steps.begin()
    }

    /// The step in which a request goes on that waited for the user: `step`, its own, so that everything it did is taken
    /// back together. When a later request has changed or taken back something in the meantime, or its step in the workspace
    /// has ended or was taken back on the screen, it is `or`: "undo" then means what happened last, and not something from
    /// before that.
    pub fn go_on(&self, step: StepId, or: StepId) -> StepId {
        if self.steps.is_over(step) || self.is_closed(step) { or } else { step }
    }

    /// The request whose step in the workspace is `id`: the one that has it open, or a new one when the engine has forgotten
    /// it, as after a restart. For a draft, which belongs to a step and may wait for days.
    pub fn step_of(&mut self, id: &str) -> StepId {
        self.steps.of(id).unwrap_or_else(|| {
            let step = self.steps.begin();
            self.steps.opened(step, id.to_string());
            step
        })
    }

    /// The user has agreed to the draft of the workspace's step `id`, which has ended with that. When it `changed` something,
    /// it is what "undo" means now.
    pub fn landed(&mut self, id: &str, changed: bool) -> StepId {
        let step = self.step_of(id);
        self.steps.closed(step);
        if changed {
            self.steps.wrote(step, self.host.now_ms(), id.to_string());
            // it knew before what else the request did, and an ended step takes nothing more
            self.steps.recorded(step, None);
        }
        step
    }

    /// Whether the workspace takes nothing more for `step`, although the engine has not ended it.
    fn is_closed(&self, step: StepId) -> bool {
        matches!((&self.workspace, self.steps.open(step)), (Some(store), Some(id)) if !store.is_open(id))
    }

    /// Before `step` does something: when the person has taken back on the screen what it wrote so far, it goes on with
    /// another step in the workspace.
    pub(super) fn renew(&mut self, step: StepId) {
        if self.is_closed(step) {
            self.steps.lost_workspace(step);
        }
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
        self.renew(step);
        self.steps.add(step, now_ms, Vec::new(), Vec::new(), vec![undo::lasting(action, Value::Object(args.clone()))]);
        self.record(step);
    }

    /// Like [`Engine::did`], as a request of its own that no engine or agent has seen.
    pub fn did_alone(&mut self, action: &str, args: &Map<String, Value>) {
        let step = self.begin_step();
        self.did(step, action, args);
        self.end_step(step);
    }

    /// No request runs any more: ends what they have opened in the workspace. `waiting` are the steps that go on when the
    /// user answers.
    pub fn settle(&mut self, waiting: &[StepId]) {
        for step in self.steps.unsettled() {
            if waiting.contains(&step) {
                // what did not work before, because the workspace was busy
                self.record(step);
            } else {
                self.end_step(step);
            }
        }
    }

    /// Ends the workspace's part of `step`. When that does not work now, the next [`Engine::settle`] tries again.
    pub(super) fn end_step(&mut self, step: StepId) {
        if !self.record(step) {
            return;
        }
        let (Some(store), Some(id)) = (&self.workspace, self.steps.open(step)) else { return };
        if !matches!(store.end_step(id), Err(Refused { code: "busy", .. })) {
            self.steps.closed(step);
        }
    }

    /// Lets the workspace know what `step` did elsewhere. After a restart it is the only one that knows what the last
    /// request was, also when that wrote nothing there. So it is told right after each change: the app may end at any
    /// moment, not only between two requests. False when the workspace is busy.
    pub(super) fn record(&mut self, step: StepId) -> bool {
        let (Some(store), Some(known)) = (&self.workspace, self.steps.get(step)) else { return true };
        let open = self.steps.open(step);
        if known.is_recorded() && open.is_none() {
            return true;
        }
        let outside = undo::outside(undo::changes(&known.journal, self.store.as_ref()), !known.restore.is_empty(), &known.lasting);
        if outside == known.told {
            self.steps.recorded(step, None);
            return true;
        }
        let begun = open.map_or_else(|| store.begin_step(), |id| Ok(id.to_string()));
        let told = begun.and_then(|id| {
            self.steps.opened(step, id.clone());
            store.set_outside(&id, &if outside.is_empty() { Value::Null } else { json!(outside) }).map(|()| (id, outside))
        });
        let busy = matches!(told, Err(Refused { code: "busy", .. }));
        if !busy {
            self.steps.recorded(step, told.ok());
        }
        !busy
    }

    /// Takes back the latest step, all of it or nothing. What nobody can take back, or not any more, stays and is named;
    /// when the step did nothing else, nothing changes: an older step is never taken in its place. The request that asks
    /// for it is not meant, whatever it has changed itself by then.
    pub(super) fn take_back(&mut self, lang: &LangPack, now_ms: i64) -> Reply {
        let refuse = |key: &str, code: &'static str, data: Value| Reply::failed(lang.messages.get(key, &[])).with_error(code, data);
        let changed = |entry: &Entry| refuse("undo_changed_since", "changed_since", undo::in_the_way(entry));
        loop {
            let Some(step) = self.steps.latest(self.began_ms, self.step) else { return self.take_back_older(lang) };
            let id = step.id();
            // after a restart only the workspace knows what the request did elsewhere
            let forgotten = step.told.is_empty();
            let changes = undo::changes(&step.journal, self.store.as_ref());
            let (changes, earlier, restore, mut stays) = if step.is_fresh(now_ms, self.undo_ttl_ms) {
                if let Some(entry) = self.steps.changed_since(step) {
                    return changed(entry);
                }
                match undo::earlier(&step.journal, self.store.as_ref(), now_ms) {
                    Ok(earlier) => (changes, earlier, step.restore.clone(), undo::outside(Vec::new(), false, &step.lasting)),
                    Err(Blocked::Changed(entry)) => return changed(&entry),
                    Err(Blocked::MovedOn(entry)) => return refuse("undo_moved_on", "moved_on", undo::in_the_way(&entry)),
                }
            } else {
                (Vec::new(), Vec::new(), Vec::new(), undo::outside(changes, !step.restore.is_empty(), &step.lasting))
            };
            if changes.is_empty() && restore.is_empty() && !step.wrote {
                return cannot(lang, stays);
            }
            // first, because only it can still refuse
            let elsewhere = match (&self.workspace, &step.workspace) {
                (Some(store), Some(at)) => match store.undo(at) {
                    Ok(taken) => Some(taken),
                    Err(Refused { code: "gone", .. }) => {
                        self.steps.lost_workspace(id);
                        continue;
                    }
                    Err(refused) => return refused_there(lang, refused),
                },
                _ => None,
            };
            if let Some(taken) = elsewhere.as_ref().filter(|_| forgotten) {
                stays.extend(taken.outside.as_array().cloned().unwrap_or_default());
            }
            let by = self.step.unwrap_or_else(|| self.steps.begin());
            self.steps.take(id, by);
            return self.put_back(lang, changes, earlier, restore, elsewhere, stays);
        }
    }

    /// The engine remembers no step, but the workspace may: from before a restart, or from very long ago.
    fn take_back_older(&mut self, lang: &LangPack) -> Reply {
        let own = self.step.and_then(|step| self.steps.open(step));
        let latest = self.workspace.as_ref().and_then(|store| store.latest_step(self.began_ms, own).map(|id| (store, id)));
        let Some((store, id)) = latest else { return cannot(lang, Vec::new()) };
        let named = |outside: Value| outside.as_array().cloned().unwrap_or_default();
        if let Some(outside) = store.only_outside(&id) {
            return cannot(lang, named(outside));
        }
        match store.undo(&id) {
            Err(Refused { code: "gone", .. }) => cannot(lang, Vec::new()),
            Err(refused) => refused_there(lang, refused),
            Ok(taken) => {
                let stays = named(taken.outside.clone());
                self.put_back(lang, Vec::new(), Vec::new(), Vec::new(), Some(taken), stays)
            }
        }
    }

    /// Puts the entries `earlier` and the settings behind the tokens `restore` back, and says what is as it was and what
    /// `stays`.
    fn put_back(&mut self, lang: &LangPack, changes: Vec<undo::Change>, earlier: Vec<undo::Earlier>, restore: Vec<String>, elsewhere: Option<TakenBack>, stays: Vec<Value>) -> Reply {
        let mut rings = Vec::new();
        let mut restored = true;
        for token in restore.iter().rev() {
            restored &= self.host.restore(token).is_ok();
        }
        for (id, before) in earlier.into_iter().rev() {
            rings.extend(self.put_entry(&id, before).map(|ring| (id, ring)));
        }
        let in_workspace = elsewhere.is_some();
        let TakenBack { undone, lost, .. } = elsewhere.unwrap_or_default();
        let mut data = undo::data(changes, undone, &rings, !restore.is_empty());
        if !lost.is_empty() {
            data["lost"] = json!(lost);
        }
        if !stays.is_empty() {
            data["not_undone"] = json!(stays);
        }
        let nothing = in_workspace && data["undone"] == json!([]) && restore.is_empty();
        if nothing {
            data["changed"] = json!(false);
        }
        let told = |key: &str| undo::worst(&rings).told(lang.messages.get(key, &[]), |key| lang.messages.get(key, &[]));
        if !restored {
            // the entries are back as they were, the phone's setting is not
            return Reply::failed(told("undo_failed")).with_error("setting_not_restored", data);
        }
        let mut text = told(if nothing { "nothing_to_undo" } else { "undone" });
        if !stays.is_empty() {
            text = format!("{text} {}", lang.messages.get("undone_except", &[("what", &in_words(lang, &stays))]));
        }
        Reply::done(text).with_data(data)
    }

    /// Makes the entry `id` what it was `before` (`None`: it was not there), and what has become of its alert if it has one.
    fn put_entry(&self, id: &str, before: Option<Entry>) -> Option<Ring> {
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

    /// The request in `failed` came to nothing: makes all entries what they were in `before` it, as a step of its own that can
    /// be taken back. `taken`: the entries when it had taken back what it was to replace, and set nothing yet.
    pub(super) fn go_back_to(&mut self, before: &[Entry], taken: &[Entry], failed: StepId) -> StepId {
        let of = |all: &[Entry], id: &str| all.iter().find(|e| e.id == id).cloned();
        let changes = |from: &[Entry], to: &[Entry]| -> Vec<Touched> {
            let ids: BTreeSet<&str> = from.iter().chain(to).map(|e| e.id.as_str()).collect();
            ids.into_iter().map(|id| Touched { id: id.to_string(), before: of(from, id), after: of(to, id) }).filter(|t| t.before != t.after).collect()
        };
        let (now, now_ms) = (self.store.all(None), self.host.now_ms());
        for Touched { id, after, .. } in changes(&now, before) {
            self.put_entry(&id, after);
        }
        // nothing is left of it, which the workspace has to know as well
        self.steps.add(failed, now_ms, changes(&now, taken), Vec::new(), Vec::new());
        self.end_step(failed);
        let again = self.steps.begin();
        self.steps.take(failed, again);
        self.steps.add(again, now_ms, changes(taken, before), Vec::new(), Vec::new());
        self.end_step(again);
        again
    }
}

/// The answer when nothing of the last request can go back: what `stays`, if there is anything.
fn cannot(lang: &LangPack, stays: Vec<Value>) -> Reply {
    if stays.is_empty() {
        // a timer that was set has rung and is gone, or there was no request
        return Reply::done(lang.messages.get("nothing_to_undo", &[])).with_error("nothing_to_undo", json!({}));
    }
    Reply::failed(lang.messages.get("cannot_undo", &[("what", &in_words(lang, &stays))])).with_error("cannot_undo", json!({"not_undone": stays}))
}

/// The answer when the workspace does not take its part back.
fn refused_there(lang: &LangPack, Refused { code, data }: Refused) -> Reply {
    let key = if code == "changed_since" { "undo_changed_since" } else { "undo_failed" };
    Reply::failed(lang.messages.get(key, &[])).with_error(code, data)
}

/// What stays, in the words of the language: "der Wecker, der Anruf". What is only counted is of a sort that is named.
pub(super) fn in_words(lang: &LangPack, stays: &[Value]) -> String {
    let mut words: Vec<String> = Vec::new();
    for fact in stays.iter().filter(|fact| fact.get("more").is_none()) {
        // what was taken away or changed has words of its own: "der Wecker" stays when it was set, not when turned off
        let (whole, family) = match (fact["did"].as_str(), fact["kind"].as_str()) {
            (Some(action), _) => (action.to_string(), action.split('.').next().unwrap_or_default()),
            (None, kind) => (format!("{}.{}", kind.unwrap_or_default(), fact["was"].as_str().unwrap_or_default()), kind.unwrap_or_default()),
        };
        let word = [whole.as_str(), family].iter().find_map(|key| lang.messages.find(&format!("lasting.{key}")));
        let word = word.unwrap_or_else(|| lang.messages.get("lasting.other", &[]));
        if !words.contains(&word) {
            words.push(word);
        }
    }
    words.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;
    use crate::store::MemoryStore;

    /// Says yes to everything it is asked for.
    struct Phone;

    impl Host for Phone {
        fn now_ms(&self) -> i64 {
            0
        }
        fn zone(&self) -> String {
            "Europe/Berlin".into()
        }
        fn has(&self, _capability: Capability) -> bool {
            true
        }
    }

    struct Nothing;

    impl StepStore for Nothing {
        fn begin_step(&self) -> Result<String, Refused> {
            Ok("s".into())
        }
        fn is_open(&self, _step: &str) -> bool {
            true
        }
        fn has_changed(&self, _step: &str) -> bool {
            false
        }
        fn set_outside(&self, _step: &str, _outside: &Value) -> Result<(), Refused> {
            Ok(())
        }
        fn end_step(&self, _step: &str) -> Result<(), Refused> {
            Ok(())
        }
        fn only_outside(&self, _step: &str) -> Option<Value> {
            None
        }
        fn latest_step(&self, _since_ms: i64, _own: Option<&str>) -> Option<String> {
            None
        }
        fn undo(&self, _step: &str) -> Result<TakenBack, Refused> {
            Err(Refused::new("gone"))
        }
    }

    #[test]
    fn whether_there_is_a_workspace_is_not_for_the_phone_to_say() {
        let mut engine = Engine::new(Arc::new(Phone), Arc::new(MemoryStore::new()));
        assert!(engine.has(Capability::Alarm) && !engine.has(Capability::Workspace));
        engine.set_workspace(Arc::new(Nothing), 0);
        assert!(engine.has(Capability::Workspace) && !engine.has(Capability::Preview));
        engine.set_previews(true);
        assert!(engine.has(Capability::Preview));
    }
}
