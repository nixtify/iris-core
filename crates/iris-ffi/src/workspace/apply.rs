//! What the person changes on the screens.

use super::answer::{failed, refused, request, Answer};
use super::query::Order;
use iris_store::notes::{self, folder, note, Sort, SortBy};
use iris_store::refusal::{self, Refusal};
use iris_store::steps::{self, persistent};
use iris_store::tags::{self, Owner};
use iris_store::workspace::{Edit, Error, Origin, Slot, Table};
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

/// A folder that has to be named, also when it is none: a note must not end up at the top level because of a typo.
#[derive(Deserialize)]
#[serde(tag = "do", deny_unknown_fields)]
enum Change {
    #[serde(rename = "folder.create")]
    CreateFolder {
        #[serde(deserialize_with = "Option::deserialize")]
        parent_id: Option<String>,
        name: String,
        #[serde(default)]
        sort: Order,
        #[serde(default)]
        desc: bool,
    },
    #[serde(rename = "folder.update")]
    UpdateFolder { id: String, name: Option<String>, sort: Option<Order>, desc: Option<bool> },
    #[serde(rename = "folder.place")]
    PlaceFolder {
        id: String,
        #[serde(deserialize_with = "Option::deserialize")]
        parent_id: Option<String>,
        slot: Option<Place>,
    },
    #[serde(rename = "folder.delete")]
    DeleteFolder {
        id: String,
        #[serde(default)]
        with_content: bool,
    },
    #[serde(rename = "note.create")]
    CreateNote {
        #[serde(deserialize_with = "Option::deserialize")]
        folder_id: Option<String>,
        title: Option<String>,
        #[serde(default)]
        body: String,
    },
    #[serde(rename = "note.update")]
    UpdateNote { id: String, title: Option<String>, body: Option<String>, pinned: Option<bool> },
    #[serde(rename = "note.place")]
    PlaceNote {
        id: String,
        #[serde(deserialize_with = "Option::deserialize")]
        folder_id: Option<String>,
        slot: Option<Place>,
    },
    #[serde(rename = "note.delete")]
    DeleteNote { id: String },
    #[serde(rename = "note.tag")]
    TagNote {
        id: String,
        #[serde(default)]
        add: Vec<String>,
        #[serde(default)]
        remove: Vec<String>,
    },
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
    change.make(e).map_err(|error| match error {
        refusal::Error::Refused(refusal) => refusal.within(&format!("changes[{at}]")).into(),
        failure => failure,
    })
}

impl Change {
    /// Returns the id of what it made.
    fn make(&self, e: &mut Edit) -> refusal::Result<Option<String>> {
        match self {
            Change::CreateFolder { parent_id, name, sort, desc } => return folder::create(e, parent_id.as_deref(), name, Sort { by: sort.by(), desc: *desc }).map(Some),
            Change::UpdateFolder { id, name, sort, desc } => {
                if let Some(name) = name {
                    folder::rename(e, id, name)?;
                }
                if sort.is_some() || desc.is_some() {
                    let row = e.need(Table::Folder, id)?;
                    let by = sort.map(Order::by).or_else(|| SortBy::from_name(row["sort"].as_str()?)).unwrap_or_default();
                    folder::set_sort(e, id, Sort { by, desc: desc.unwrap_or(row["sort_desc"] == json!(1)) })?;
                }
            }
            Change::PlaceFolder { id, parent_id, slot } => {
                folder::move_to(e, id, parent_id.as_deref())?;
                if let Some(slot) = slot {
                    folder::reorder(e, id, slot.slot())?;
                }
            }
            Change::DeleteFolder { id, with_content } => drop(folder::delete(e, id, *with_content)?),
            Change::CreateNote { folder_id, title, body } => {
                let title = title.clone().or_else(|| notes::title_of(body)).unwrap_or_default();
                return note::create(e, folder_id.as_deref(), &title, body).map(Some);
            }
            Change::UpdateNote { id, title, body, pinned } => {
                if let Some(title) = title {
                    note::rename(e, id, title)?;
                }
                if let Some(body) = body {
                    note::set_text(e, id, body)?;
                }
                if let Some(pinned) = pinned {
                    note::set_pinned(e, id, *pinned)?;
                }
            }
            Change::PlaceNote { id, folder_id, slot } => {
                note::move_to(e, id, folder_id.as_deref())?;
                if let Some(slot) = slot {
                    note::reorder(e, id, slot.slot())?;
                }
            }
            Change::DeleteNote { id } => note::delete(e, id)?,
            Change::TagNote { id, add, remove } => {
                for (field, names) in [("remove", remove), ("add", add)] {
                    for (at, name) in names.iter().enumerate() {
                        let done = if field == "add" { tags::add(e, Owner::Note, id, name).map(drop) } else { tags::remove(e, Owner::Note, id, name) };
                        done.map_err(|error| about_a_tag(error, &format!("{field}[{at}]")))?;
                    }
                }
            }
        }
        Ok(None)
    }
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
