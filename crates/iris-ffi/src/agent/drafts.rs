//! Drafts of the notes across the boundary: what a turn builds in one becomes a question to the user, and their answer is
//! carried out here. The workspace holds the draft, also over a restart, and the desk holds the question. Where the two
//! differ the workspace is right ([`AgentSlot::sync_draft`]).

use super::run::Run;
use super::{AgentSlot, Turn};
use iris_agent::{Asked, DraftRef, Drafts, Proposed};
use iris_core::actions::registry;
use iris_core::{Capability, Engine};
use iris_store::steps::{kind, persistent, refused, refused_draft};
use iris_store::workspace::{BroughtBack, Draft, DraftFault, DraftState, Error, Named, Result};
use iris_store::Workspace;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::sync::{Arc, Mutex, PoisonError};

/// How many titles a result names, and how much of each.
const NAMED_MAX: usize = 10;
const TITLE_CHARS: usize = 80;

/// The notes, and whether the app shows drafts of them.
#[derive(Default)]
pub(super) struct Previews {
    store: Option<Arc<Workspace>>,
    shown: bool,
    /// The draft whose question the user has dismissed while it still waits to be dropped.
    dismissed: Option<DraftRef>,
}

/// What a running turn has to do with drafts.
#[derive(Default)]
pub(super) struct Drafting {
    /// `None` when the app shows no drafts.
    store: Option<Arc<Workspace>>,
    /// The user wanted a finished draft otherwise, and nothing of it is different yet.
    as_shown: Cell<bool>,
    /// What came back when a draft was given up, for the app.
    pub abandoned: RefCell<Option<Value>>,
}

impl Drafting {
    pub fn shown(&self) -> bool {
        self.store.is_some()
    }

    fn waiting(&self) -> Option<(&Workspace, Draft)> {
        let store = self.store.as_deref()?;
        store.draft().ok().flatten().map(|draft| (store, draft))
    }

    /// The draft now holds something the user has not seen.
    pub fn changed(&self) {
        self.as_shown.set(false);
    }
}

impl AgentSlot {
    /// The notes the drafts are of.
    pub(crate) fn set_workspace(&self, store: Arc<Workspace>) {
        self.previews().store = Some(store);
    }

    /// The app shows drafts from now on. One that waits from before a restart is asked about again, in the language `lang`.
    pub(crate) fn show_drafts(&self, engine: &Mutex<Engine>, now: i64, lang: &str) {
        let _pass = self.gate.enter();
        self.previews().shown = true;
        engine.lock().unwrap().set_previews(true);
        self.sync_draft(engine, now, lang);
        self.keep_step(&mut engine.lock().unwrap(), now, || Turn::of_a_draft(lang));
    }

    fn previews(&self) -> std::sync::MutexGuard<'_, Previews> {
        self.previews.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn drafts(&self) -> Option<Arc<Workspace>> {
        let previews = self.previews();
        previews.store.clone().filter(|_| previews.shown)
    }

    pub(super) fn drafting(&self) -> Drafting {
        Drafting { store: self.drafts(), ..Drafting::default() }
    }

    /// No turn runs: there is a question about the draft that waits, and about no other. It is missing after a restart, and
    /// after a yes when something was in the way.
    pub(super) fn sync_draft(&self, engine: &Mutex<Engine>, now: i64, lang: &str) {
        let Some(store) = self.drafts() else { return };
        // when the file is busy the next turn sees to it
        let Ok(waiting) = store.draft() else { return };
        let waiting = waiting.filter(|draft| draft.state == DraftState::Previewing);
        // the user has said no, and that is about to be carried out
        if waiting.as_ref().is_some_and(|draft| self.previews().dismissed.as_ref() == Some(&reference(draft))) {
            return;
        }
        if self.desk.asks_about(waiting.as_ref().map(reference).as_ref()) {
            return;
        }
        let Some(draft) = waiting else { return };
        match proposed(engine, &store, &draft, lang) {
            // what the notes are called may be the words of others
            Ok(Some(proposed)) => drop(self.desk.propose(proposed, Asked { lang, imported: false, quotes: true, last: false }, now)),
            Ok(None) => drop(store.reject_draft(&draft.id)),
            // nobody can say yes to it any more, and it would be in the way of every other
            Err(Error::Draft(DraftFault::Lost)) => drop(store.abort_draft(&draft.id)),
            Err(_) => {}
        }
    }

    /// The question about a draft has a turn on record, so that its step stays open until the user has decided.
    pub(super) fn keep_step(&self, engine: &mut Engine, now: i64, turn: impl FnOnce() -> Turn) {
        let Some(question) = self.desk.questions(now).into_iter().find(|q| q.about_draft.is_some()) else { return };
        let Some(Ok(Some(draft))) = self.drafts().map(|store| store.draft()) else { return };
        let step = engine.step_of(&draft.step_id);
        self.turns().entry(question.id).or_insert_with(|| Turn { step, ..turn() }).step = step;
    }

    /// From here until `None`: the user's no to this draft is on its way, so nobody asks about it anew.
    pub(super) fn dismissing(&self, draft: Option<&DraftRef>) {
        self.previews().dismissed = draft.cloned();
    }

    /// The user has dismissed the question about `draft`, and no turn goes on with that.
    pub(super) fn discard(&self, draft: &DraftRef) -> Option<Value> {
        Some(discard(self.drafts()?.as_ref(), draft))
    }
}

impl Drafts for Run<'_> {
    fn building(&self) -> bool {
        self.drafting.waiting().is_some_and(|(_, draft)| draft.state == DraftState::Building)
    }

    fn propose(&self, lang: &str) -> std::result::Result<Option<Proposed>, String> {
        let Some((store, draft)) = self.drafting.waiting().filter(|(_, draft)| draft.state == DraftState::Building) else { return Ok(None) };
        let ask = || -> Result<Option<Proposed>> {
            let draft = twice(|| store.freeze_draft(&draft.id))?;
            let proposed = proposed(self.engine, store, &draft, lang)?;
            if proposed.is_none() {
                twice(|| store.reject_draft(&draft.id))?;
            }
            // what was changed at once before the draft began is in it now, so it is not done any more
            let mut at = 0;
            self.replies.borrow_mut().retain(|reply| {
                at += 1;
                at <= self.settled.get() || !registry().get(&reply.intent).is_some_and(|action| action.need.contains(&Capability::Workspace))
            });
            Ok(proposed)
        };
        ask().map_err(|error| code(error)["error"].as_str().unwrap_or_default().to_string())
    }

    fn abandon(&self) {
        let Some((store, draft)) = self.drafting.waiting().filter(|(_, draft)| draft.state == DraftState::Building) else { return };
        if self.drafting.as_shown.take() && twice(|| store.freeze_draft(&draft.id)).is_ok() {
            // it is as the user has seen it, so it goes on waiting
            return;
        }
        let back = match twice(|| store.abort_draft(&draft.id)) {
            Ok(BroughtBack { back, missing }) => json!({"back": titles(&back), "missing": titles(&missing)}),
            Err(error) => code(error),
        };
        *self.drafting.abandoned.borrow_mut() = Some(back);
    }

    fn commit(&self, draft: &DraftRef) -> Value {
        let Some((store, waiting)) = self.drafting.waiting().filter(|(_, waiting)| waiting.id == draft.id) else { return gone() };
        match twice(|| store.commit_draft(&draft.id, draft.revision)) {
            Ok(changed) => {
                let mut engine = self.engine.lock().unwrap();
                if engine.landed(&waiting.step_id, changed) == self.step.get() {
                    // the yes has ended it: what the model does now is taken back by itself
                    self.step.set(engine.begin_step());
                }
                self.settled.set(self.replies.borrow().len());
                json!({"ok": true, "draft": "kept"})
            }
            Err(error) => code(error),
        }
    }

    fn reject(&self, draft: &DraftRef) -> Value {
        self.drafting.store.as_deref().map_or_else(gone, |store| discard(store, draft))
    }

    fn resume(&self, draft: &DraftRef) -> Value {
        let Some(store) = self.drafting.store.as_deref() else { return gone() };
        match twice(|| store.resume_draft(&draft.id)) {
            Ok(draft) => {
                self.step.set(self.engine.lock().unwrap().step_of(&draft.step_id));
                self.drafting.as_shown.set(true);
                self.settled.set(self.replies.borrow().len());
                json!({"ok": true, "draft": "open"})
            }
            Err(error) => code(error),
        }
    }
}

fn reference(draft: &Draft) -> DraftRef {
    DraftRef { id: draft.id.clone(), revision: draft.revision, step: draft.step_id.clone() }
}

/// What the user is asked about the finished `draft`. `None`: it leaves everything as it is.
fn proposed(engine: &Mutex<Engine>, store: &Workspace, draft: &Draft, lang: &str) -> Result<Option<Proposed>> {
    let Some(words) = engine.lock().unwrap().words(lang) else { return Ok(None) };
    let proposal = iris_skills::proposal(&store.open_draft(&draft.id)?, &words)?;
    Ok(proposal.map(|p| Proposed { draft: reference(draft), facts: p.facts, spoken: p.spoken, yes: p.yes }))
}

/// Drops the draft. `undone`: what the request had changed before it began one, which goes too.
fn discard(store: &Workspace, draft: &DraftRef) -> Value {
    match twice(|| store.reject_draft(&draft.id)) {
        Ok(undone) if undone.is_empty() => json!({"ok": true, "draft": "discarded"}),
        Ok(undone) => json!({"ok": true, "draft": "discarded", "undone": titles(&undone)}),
        Err(error) => code(error),
    }
}

fn twice<T>(write: impl FnMut() -> Result<T>) -> Result<T> {
    persistent(write, |error| matches!(error, Error::Busy))
}

fn titles(rows: &[Named]) -> Vec<Value> {
    let title = |name: &str| name.chars().take(TITLE_CHARS).collect::<String>();
    let mut titles: Vec<Value> = rows.iter().take(NAMED_MAX).map(|row| json!({"kind": kind(row.table), "title": title(&row.name)})).collect();
    if rows.len() > NAMED_MAX {
        titles.push(json!({"more": rows.len() - NAMED_MAX}));
    }
    titles
}

fn code(error: Error) -> Value {
    let refused = match &error {
        Error::Draft(fault) => refused_draft(fault),
        _ => refused(error),
    };
    let mut result = json!({"ok": false, "error": refused.code});
    for (name, value) in refused.data.as_object().into_iter().flatten() {
        result[name] = value.clone();
    }
    result
}

fn gone() -> Value {
    code(DraftFault::Gone.into())
}
