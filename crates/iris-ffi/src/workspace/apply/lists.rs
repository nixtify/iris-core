//! Changes of lists, their sections and items.

use super::super::query::ListOrder;
use super::{tag, Place};
use iris_store::lists::{item, list, section, Content, Due, DueTime, Sort, Target};
use iris_store::refusal::{self, Refusal};
use iris_store::tags::Owner;
use iris_store::workspace::Edit;
use serde::{Deserialize, Deserializer};

#[derive(Deserialize)]
#[serde(tag = "do", deny_unknown_fields)]
pub(super) enum Change {
    #[serde(rename = "list.create")]
    CreateList {
        name: String,
        #[serde(default)]
        color: String,
        #[serde(default)]
        sort: ListOrder,
        #[serde(default)]
        desc: bool,
    },
    #[serde(rename = "list.update")]
    UpdateList { id: String, name: Option<String>, color: Option<String>, sort: Option<ListOrder>, desc: Option<bool> },
    #[serde(rename = "list.place")]
    PlaceList { id: String, slot: Place },
    #[serde(rename = "list.delete")]
    DeleteList {
        id: String,
        #[serde(default)]
        with_content: bool,
    },
    #[serde(rename = "section.create")]
    CreateSection { list_id: String, name: String },
    #[serde(rename = "section.update")]
    UpdateSection { id: String, name: String },
    #[serde(rename = "section.place")]
    PlaceSection { id: String, slot: Place },
    #[serde(rename = "section.delete")]
    DeleteSection { id: String },
    #[serde(rename = "item.create")]
    CreateItem {
        list_id: Option<String>,
        section_id: Option<String>,
        parent_id: Option<String>,
        slot: Option<Place>,
        title: String,
        /// Everything else in it. An object of its own, because `serde` cannot refuse unknown fields in a flattened one.
        #[serde(default)]
        content: Fields,
    },
    #[serde(rename = "item.update")]
    UpdateItem {
        id: String,
        title: Option<String>,
        #[serde(default)]
        content: Fields,
    },
    #[serde(rename = "item.place")]
    PlaceItem { id: String, list_id: Option<String>, section_id: Option<String>, parent_id: Option<String>, slot: Option<Place> },
    #[serde(rename = "item.check")]
    CheckItem { id: String, done: bool },
    #[serde(rename = "item.delete")]
    DeleteItem {
        id: String,
        #[serde(default)]
        with_subtasks: bool,
    },
    #[serde(rename = "item.tag")]
    TagItem {
        id: String,
        #[serde(default)]
        add: Vec<String>,
        #[serde(default)]
        remove: Vec<String>,
    },
}

/// What can be set of an item besides its title. What is missing stays; `null`, or an empty text, takes it away.
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Fields {
    description: Option<String>,
    #[serde(deserialize_with = "given")]
    quantity: Option<Option<f64>>,
    unit: Option<String>,
    remark: Option<String>,
    #[serde(deserialize_with = "given")]
    due: Option<Option<Day>>,
    priority: Option<i64>,
    #[serde(deserialize_with = "given")]
    place_id: Option<Option<String>>,
}

/// A field that is there, if only as `null`.
fn given<'de, T: Deserialize<'de>, D: Deserializer<'de>>(value: D) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(value).map(Some)
}

/// `time` goes with `zone`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Day {
    date: String,
    time: Option<String>,
    zone: Option<String>,
}

impl Fields {
    fn set(&self, content: &mut Content) -> refusal::Result<()> {
        let texts = [(&self.description, &mut content.description), (&self.unit, &mut content.unit), (&self.remark, &mut content.remark)];
        for (text, field) in texts {
            if let Some(text) = text {
                field.clone_from(text);
            }
        }
        if let Some(quantity) = self.quantity {
            content.quantity = quantity;
        }
        if let Some(priority) = self.priority {
            content.priority = priority;
        }
        if let Some(place) = &self.place_id {
            content.place_id.clone_from(place);
        }
        if let Some(day) = &self.due {
            content.due = day.as_ref().map(Day::due).transpose()?;
        }
        Ok(())
    }
}

impl Day {
    fn due(&self) -> refusal::Result<Due> {
        let time = match (&self.time, &self.zone) {
            (None, _) => None,
            (Some(time), Some(zone)) => Some(DueTime { time: time.clone(), zone: zone.clone() }),
            (Some(_), None) => return Err(Refusal::Invalid { field: "due_zone".into(), fault: None }.into()),
        };
        Ok(Due { date: self.date.clone(), time })
    }
}

/// The place an item goes to: below another one, in a section, or above all sections of a list.
fn target<'a>(list: &'a Option<String>, section: &'a Option<String>, parent: &'a Option<String>) -> Option<Target<'a>> {
    let parent = parent.as_deref().map(Target::Item);
    parent.or_else(|| section.as_deref().map(Target::Section)).or_else(|| list.as_deref().map(Target::AboveSections))
}

impl Change {
    /// Returns the id of what it made.
    pub fn make(&self, e: &mut Edit) -> refusal::Result<Option<String>> {
        match self {
            Change::CreateList { name, color, sort, desc } => return list::create(e, name, color, Sort { by: sort.by(), desc: *desc }).map(Some),
            Change::UpdateList { id, name, color, sort, desc } => {
                if let Some(name) = name {
                    list::rename(e, id, name)?;
                }
                if let Some(color) = color {
                    list::set_color(e, id, color)?;
                }
                if sort.is_some() || desc.is_some() {
                    let old = list::all(e)?.into_iter().find(|list| list.id == *id).map(|list| list.sort).unwrap_or_default();
                    list::set_sort(e, id, Sort { by: sort.map_or(old.by, ListOrder::by), desc: desc.unwrap_or(old.desc) })?;
                }
            }
            Change::PlaceList { id, slot } => list::reorder(e, id, slot.slot())?,
            Change::DeleteList { id, with_content } => drop(list::delete(e, id, *with_content)?),
            Change::CreateSection { list_id, name } => return section::create(e, list_id, name).map(Some),
            Change::UpdateSection { id, name } => section::rename(e, id, name)?,
            Change::PlaceSection { id, slot } => section::reorder(e, id, slot.slot())?,
            Change::DeleteSection { id } => drop(section::delete(e, id)?),
            Change::CreateItem { list_id, section_id, parent_id, slot, title, content } => {
                let target = target(list_id, section_id, parent_id).ok_or_else(|| Refusal::Invalid { field: "list_id".into(), fault: None })?;
                let mut new = Content::titled(title);
                content.set(&mut new)?;
                let id = item::create(e, target, &new)?;
                if let Some(slot) = slot {
                    item::reorder(e, &id, slot.slot())?;
                }
                return Ok(Some(id));
            }
            Change::UpdateItem { id, title, content } => {
                let mut new = item::get(e, id)?.content;
                if let Some(title) = title {
                    new.title.clone_from(title);
                }
                content.set(&mut new)?;
                item::update(e, id, |content| *content = new)?;
            }
            Change::PlaceItem { id, list_id, section_id, parent_id, slot } => {
                if let Some(target) = target(list_id, section_id, parent_id) {
                    item::move_to(e, id, target)?;
                }
                if let Some(slot) = slot {
                    item::reorder(e, id, slot.slot())?;
                }
            }
            Change::CheckItem { id, done } => drop(if *done { item::complete(e, id)? } else { item::reopen(e, id)? }),
            Change::DeleteItem { id, with_subtasks } => drop(item::delete(e, &[id], *with_subtasks).map_err(about_the_item)?),
            Change::TagItem { id, add, remove } => tag(e, Owner::Task, id, add, remove)?,
        }
        Ok(None)
    }
}

/// The store deletes several and names one of them; here it is always the only one.
fn about_the_item(error: refusal::Error) -> refusal::Error {
    match error {
        refusal::Error::Refused(refusal) => refusal.at("id").into(),
        failure => failure,
    }
}
