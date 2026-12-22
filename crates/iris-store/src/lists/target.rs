//! Where an item goes, new or moved.

use super::{section, tree};
use crate::refusal::Result;
use crate::rows::{columns, known};
use crate::workspace::{Reader, Row, Table};

/// A place for an item, by id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    /// The top level of a list. An item that comes from a section goes into the one of the same name there, if there is
    /// one; otherwise it is above all sections, like a new item.
    List(&'a str),
    /// The top level of a list, above all sections.
    AboveSections(&'a str),
    /// The top level of a section, in the section's list.
    Section(&'a str),
    /// Below another item, as its subtask.
    Item(&'a str),
}

/// The three columns that say where an item is. A subtask has no section of its own: it is where its parent is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Spot {
    pub list_id: String,
    pub section_id: Option<String>,
    pub parent_id: Option<String>,
}

impl Spot {
    pub fn columns(&self) -> Row {
        columns([
            ("list_id", self.list_id.as_str().into()),
            ("section_id", self.section_id.as_deref().into()),
            ("parent_id", self.parent_id.as_deref().into()),
        ])
    }
}

impl Target<'_> {
    /// `from` is the item that moves, `None` for a new one.
    pub(super) fn spot(self, r: &Reader, from: Option<&str>) -> Result<Spot> {
        let top = |list_id: &str, section_id: Option<String>| Spot { list_id: list_id.into(), section_id, parent_id: None };
        Ok(match self {
            Target::List(id) => {
                known(r, Table::List, id, "list_id")?;
                let name = from.map(|item| section_of(r, item)).transpose()?.flatten().map(|section| section.name);
                top(id, name.map(|name| section::find(r, id, &name)).transpose()?.flatten().map(|section| section.id))
            }
            Target::AboveSections(id) => {
                known(r, Table::List, id, "list_id")?;
                top(id, None)
            }
            Target::Section(id) => top(&text(&known(r, Table::Section, id, "section_id")?, "list_id"), Some(id.into())),
            Target::Item(id) => {
                let list_id = text(&known(r, Table::Task, id, "parent_id")?, "list_id");
                Spot { list_id, section_id: None, parent_id: Some(id.into()) }
            }
        })
    }
}

/// The section an item is in, which for a subtask is that of the item at the top.
pub(super) fn section_of(r: &Reader, item: &str) -> Result<Option<section::Section>> {
    let Some(top) = tree::upwards(r, item)?.pop() else { return Ok(None) };
    section::of_item(r, &top)
}

fn text(row: &Row, column: &str) -> String {
    row[column].as_str().unwrap_or_default().to_string()
}
