//! What a request builds in a draft instead of doing it at once: a larger change of the notes. The tools fill the draft
//! ([`crate::Executor::drafts`]); here is what becomes of it when the turn ends. An answer of the model makes it a
//! question to the user, any other end gives it up.

use super::{Done, Executor};
use iris_core::actions::registry;
use iris_core::tool::Risk;
use iris_core::Capability;
use serde::Serialize;
use serde_json::{json, Map, Value};

/// The id of the action a question about a draft is about. The tool of that name begins one.
pub const DRAFT: &str = "entry.draft";

/// One state of a draft. When it is changed after the user has seen it, the revision is another one, and a yes to the
/// earlier one does nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DraftRef {
    pub id: String,
    pub revision: i64,
    /// The step the whole change becomes with a yes, for the host's undo of exactly this one.
    pub step: String,
}

/// A finished draft, as the user is asked about it. None of it comes from the model.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposed {
    pub draft: DraftRef,
    /// What it does, for the question and for the model.
    pub facts: Map<String, Value>,
    /// The same as a sentence to say aloud.
    pub spoken: String,
    /// The yes when it deletes something; it must then say so. `None`: nothing is deleted.
    pub yes: Option<String>,
}

/// The drafts of a host that shows them to the user. There is at most one at a time.
pub trait Drafts {
    /// Whether the running request builds one. From then on everything it changes in the notes goes there.
    fn building(&self) -> bool;

    /// The model has answered: ends the building and says what came of it. `None`: nothing would change, or the request
    /// has no draft. The error is a stable code.
    fn propose(&self, lang: &str) -> Result<Option<Proposed>, String>;

    /// The request ends without an answer: gives up what it was building. Nothing happens to a draft that is finished.
    fn abandon(&self);

    /// The user said yes. The result is for the model and the app, as of [`Executor::execute`]. When something is in the
    /// way nothing is done, and the draft goes on waiting.
    fn commit(&self, draft: &DraftRef) -> Value;

    /// The user said no.
    fn reject(&self, draft: &DraftRef) -> Value;

    /// The user wants it otherwise: the running request goes on building it.
    fn resume(&self, draft: &DraftRef) -> Value;
}

/// Gives up the draft of a turn that ends before it is [`Building::proposed`], whichever way that is, a panic too.
pub(super) struct Building<'a>(Option<&'a dyn Drafts>);

impl<'a> Building<'a> {
    pub fn new(executor: &'a dyn Executor) -> Self {
        Self(executor.drafts())
    }

    /// What the user is to be asked, after an answer of the model. `done` is what the turn did: what of it counts already
    /// belongs to the question.
    pub fn proposed(self, lang: &str, done: &[Done]) -> Result<Option<Proposed>, String> {
        let Some(drafts) = self.0.filter(|drafts| drafts.building()) else { return Ok(None) };
        let proposed = drafts.propose(lang)?;
        Ok(proposed.map(|mut proposed| {
            let done: Vec<&str> = done.iter().filter(|d| counts(d)).map(|d| d.id.as_str()).collect();
            if !done.is_empty() {
                proposed.facts.insert("done".into(), json!(done));
            }
            proposed
        }))
    }
}

impl Drop for Building<'_> {
    fn drop(&mut self) {
        if let Some(drafts) = self.0 {
            drafts.abandon();
        }
    }
}

/// Whether it changed something that the draft does not hold.
fn counts(done: &Done) -> bool {
    done.risk != Risk::Read && done.result["ok"] == true && !is_held(done)
}

/// Whether what the action does is in the draft of its turn: also what was changed at once before the draft began.
fn is_held(done: &Done) -> bool {
    !done.for_good && registry().get(&done.id).is_some_and(|action| action.need.contains(&Capability::Workspace))
}

/// Drops from `done` what was only in a draft that has been given up.
pub(super) fn forget(done: &mut Vec<Done>) {
    done.retain(|done| done.result["preview"] != true);
}

/// Marks what a turn has `done` that waits for the user now, as the results in the draft say it themselves.
pub(super) fn mark(done: &mut [Done]) {
    for of_the_draft in done.iter_mut().filter(|d| d.risk != Risk::Read && d.result["ok"] == true && is_held(d)) {
        of_the_draft.result["preview"] = json!(true);
    }
}

/// Whether the running request builds a draft: then nothing else may ask the user, one question at a time.
pub(super) fn building(executor: &dyn Executor) -> bool {
    executor.drafts().is_some_and(Drafts::building)
}
