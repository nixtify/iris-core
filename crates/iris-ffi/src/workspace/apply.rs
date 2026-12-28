//! What the person changes on the screens.

mod lists;
mod notes;

use super::answer::{failed, refused, request, Answer};
use iris_store::refusal::{self, Refusal};
use iris_store::steps::{self, persistent};
use iris_store::tags::{self, Owner};
use iris_store::workspace::{Edit, Error, Origin, Slot};
use iris_store::Workspace;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Apply {
    changes: Vec<Change>,
    #[serde(default)]
    label: String,
    /// The open step it goes on with.
    #[serde(default)]
    step: Option<String>,
    #[serde(default)]
    keep_open: bool,
}

/// Which of the two has the change is told by its `do`.
#[derive(Deserialize)]
#[serde(untagged)]
enum Change {
    Notes(notes::Change),
    Lists(Box<lists::Change>),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Place {
    First,
    Last,
    After(String),
}

impl Place {
    fn slot(&self) -> Slot<'_> {
        match self {
            Place::First => Slot::First,
            Place::Last => Slot::Last,
            Place::After(id) => Slot::After(id),
        }
    }
}

pub(super) fn run(store: &Workspace, json: &str) -> Answer {
    let Apply { changes, label, step, keep_open } = request(json)?;
    let goes_on = step.is_some();
    let step = match step {
        Some(id) => {
            if store.step(&id).map_err(failed)?.origin != Origin::User {
                return Err(json!({"error": "not_yours"}));
            }
            id
        }
        None => persistent(|| store.begin_step(Origin::User, None, &label), is_busy).map_err(failed)?,
    };
    let done = persistent(|| store.try_edit(&step, |e| changes.iter().enumerate().map(|(at, change)| make(e, at, change)).collect::<refusal::Result<Vec<_>>>()), |e| matches!(e, refusal::Error::Store(e) if is_busy(e)));
    // one that cannot be ended now can still be taken back
    let end = || persistent(|| store.end_step(&step), is_busy).unwrap_or(true);
    match done {
        Ok(ids) => {
            let undoable = keep_open || end();
            Ok(json!({"ids": ids, "step": undoable.then_some(&step)}))
        }
        Err(error) => {
            if !goes_on {
                end();
            }
            Err(refused(error))
        }
    }
}

fn is_busy(error: &Error) -> bool {
    matches!(error, Error::Busy)
}

fn make(e: &mut Edit, at: usize, change: &Change) -> refusal::Result<Option<String>> {
    let made = match change {
        Change::Notes(change) => change.make(e),
        Change::Lists(change) => change.make(e),
    };
    made.map_err(|error| match error {
        refusal::Error::Refused(refusal) => refusal.within(&format!("changes[{at}]")).into(),
        failure => failure,
    })
}

/// Gives a note or an item tags and takes others from it.
fn tag(e: &mut Edit, owner: Owner, id: &str, add: &[String], remove: &[String]) -> refusal::Result<()> {
    for (at, name) in remove.iter().enumerate() {
        tags::remove(e, owner, id, name).map_err(|error| about_a_tag(error, &format!("remove[{at}]")))?;
    }
    for (at, name) in add.iter().enumerate() {
        tags::add(e, owner, id, name).map_err(|error| about_a_tag(error, &format!("add[{at}]")))?;
    }
    Ok(())
}

/// The store names the parameter `tag`; here that is one of several.
fn about_a_tag(error: refusal::Error, place: &str) -> refusal::Error {
    match error {
        refusal::Error::Refused(refusal @ (Refusal::NotFound { .. } | Refusal::Invalid { .. })) if refusal.field() == "tag" => refusal.at(place).into(),
        other => other,
    }
}

pub(super) fn undo(store: &Workspace, step: &str) -> Answer {
    let taken = persistent(|| store.undo(step), is_busy).map_err(failed)?;
    let undone: Vec<Value> = taken.changes.iter().map(|c| json!({"id": c.row.id, "kind": steps::kind(c.row.table), "title": c.row.name, "was": c.was.code()})).collect();
    let outside = if taken.step.effects.is_null() { json!([]) } else { taken.step.effects };
    Ok(json!({"step": taken.by, "changed": !undone.is_empty(), "undone": undone, "lost": steps::lost(&taken.lost), "not_undone": outside}))
}
