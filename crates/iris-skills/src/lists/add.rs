//! `list.add`: up to twenty items for one section of one list, or below one item. All of them or none.

use super::items::{self, due_of, priority};
use super::{named, placed, Did};
use crate::data::known;
use crate::workspace::{about, Access, Outcome};
use iris_core::actions::Args;
use iris_core::Cx;
use iris_store::lists::list::{self, List};
use iris_store::lists::{contents, item, section, Content, Line, Sort, Target};
use iris_store::refusal::{Error, Result};
use iris_store::short::Ids;
use iris_store::text::fold_name;
use iris_store::workspace::{Edit, Table};
use jiff::tz::TimeZone;
use serde_json::json;

/// Where the items go, and what had to be made for it.
struct Place {
    list_id: String,
    section_id: Option<String>,
    parent_id: Option<String>,
    list_created: bool,
    section_created: bool,
}

/// `{"list", "section"?, "parent"?, "items": [{"id", "title"}], "already"?: [...], "list_created"?, "section_created"?}`.
/// What is open there already is not added a second time: the model learns of it and can change its quantity.
pub(super) fn add(store: &Access, args: &Args, cx: &mut Cx) -> Did {
    let zone = cx.now.time_zone().clone();
    let wanted = args.objects("items").iter().enumerate().map(|(at, item)| content(item, &zone).map_err(|no| no.within(&format!("items[{at}]")))).collect::<Outcome<Vec<_>>>()?;
    let list = match args.text("list") {
        Some(name) => named::known(store, cx, name, "list")?,
        None => None,
    };
    let (titles, data) = store.write(cx, |e| {
        let place = place(e, args, list.as_ref())?;
        let there = there(e, &place, &zone)?;
        let target = match (&place.parent_id, &place.section_id) {
            (Some(parent), _) => Target::Item(parent),
            (None, Some(section)) => Target::Section(section),
            (None, None) => Target::AboveSections(&place.list_id),
        };
        let (mut added, mut already): (Vec<String>, Vec<&str>) = (Vec::new(), Vec::new());
        for (at, content) in wanted.iter().enumerate() {
            let title = fold_name(content.title.trim());
            if let Some(line) = there.iter().find(|line| fold_name(&line.item.content.title) == title) {
                already.push(&line.item.id);
                continue;
            }
            if wanted[..at].contains(content) {
                continue;
            }
            added.push(item::create(e, target, content).map_err(|error| match error {
                Error::Refused(refusal) => refusal.within(&format!("items[{at}]")).into(),
                store => store,
            })?);
        }
        let ids = Ids::of(e, Table::Task)?;
        let line = |id: &String| Ok(json!({"id": ids.short(id), "title": item::get(e, id)?.content.title}));
        let items = added.iter().map(line).collect::<Result<Vec<_>>>()?;
        let already = already.into_iter().map(|id| Ok(items::without(placed(e, &zone, &ids, &item::get(e, id)?)?, "list"))).collect::<Result<Vec<_>>>()?;
        let titles: Vec<String> = items.iter().filter_map(|item| item["title"].as_str().map(str::to_string)).collect();
        let list = e.need(Table::List, &place.list_id)?["name"].clone();
        let section = place.section_id.as_ref().map(|id| e.need(Table::Section, id)).transpose()?.map(|section| section["name"].clone());
        let data = known(json!({
            "list": list,
            "section": section,
            "parent": place.parent_id.as_ref().map(|id| ids.short(id)),
            "items": items,
            "already": (!already.is_empty()).then_some(already),
            "list_created": place.list_created.then_some(true),
            "section_created": place.section_created.then_some(true),
        }));
        Ok((titles, data))
    })?;
    let named = |key: &str| data[key].as_str().unwrap_or_default().to_string();
    let said = if titles.is_empty() {
        cx.msg("changed", &[("list", &named("list"))])
    } else {
        cx.messages.plural("added", titles.len() as i64, &[("items", &super::offline::spoken(cx, &titles)), ("list", &named("list"))])
    };
    Ok((said, data))
}

/// One entry of the call.
fn content(item: &Args, zone: &TimeZone) -> Outcome<Content> {
    let text = |name: &str| item.text(name).unwrap_or_default().to_string();
    Ok(Content {
        title: text("title"),
        quantity: item.number("quantity"),
        unit: text("unit"),
        remark: text("remark"),
        due: due_of(item, None, zone)?,
        priority: priority(item).unwrap_or_default(),
        ..Content::default()
    })
}

/// The place the call names. A list and a section that are not there yet are made.
fn place(e: &mut Edit, args: &Args, list: Option<&List>) -> Result<Place> {
    if let Some(parent) = args.text("parent") {
        let parent = item::get(e, Ids::of(e, Table::Task)?.find(parent, "parent")?)?;
        return Ok(Place { list_id: parent.list_id, section_id: None, parent_id: Some(parent.id), list_created: false, section_created: false });
    }
    let list_id = match list {
        Some(list) => list.id.clone(),
        None => list::create(e, args.text("list").unwrap_or_default(), "", Sort::default()).map_err(about("list"))?,
    };
    let mut place = Place { list_id, section_id: None, parent_id: None, list_created: list.is_none(), section_created: false };
    if let Some(name) = args.text("section") {
        let found = section::find(e, &place.list_id, name)?;
        place.section_created = found.is_none();
        place.section_id = Some(match found {
            Some(section) => section.id,
            None => section::create(e, &place.list_id, name).map_err(about("section"))?,
        });
    }
    Ok(place)
}

/// The open items among which one with the same title would be a second one: those of the same parent or section, and
/// above all sections. A call that names no section means the whole list.
fn there(e: &Edit, place: &Place, zone: &TimeZone) -> Result<Vec<Line>> {
    let listing = contents(e, &place.list_id, zone, None)?;
    let sections = listing.sections.into_iter().filter(|(section, _)| place.section_id.as_ref().is_none_or(|id| *id == section.id));
    let lines = listing.items.into_iter().chain(sections.flat_map(|(_, lines)| lines));
    Ok(lines.filter(|line| line.item.completed_at.is_none() && line.item.parent_id == place.parent_id).collect())
}
