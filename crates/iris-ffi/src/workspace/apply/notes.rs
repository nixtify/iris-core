//! Changes of folders and notes.

use super::super::query::Order;
use super::{tag, Place};
use iris_store::notes::{self, folder, note, Sort, SortBy};
use iris_store::refusal;
use iris_store::tags::Owner;
use iris_store::workspace::{Edit, Table};
use serde::Deserialize;
use serde_json::json;

/// A folder that has to be named, also when it is none: a note must not end up at the top level because of a typo.
#[derive(Deserialize)]
#[serde(tag = "do", deny_unknown_fields)]
pub(super) enum Change {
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

impl Change {
    /// Returns the id of what it made.
    pub fn make(&self, e: &mut Edit) -> refusal::Result<Option<String>> {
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
            Change::TagNote { id, add, remove } => tag(e, Owner::Note, id, add, remove)?,
        }
        Ok(None)
    }
}

