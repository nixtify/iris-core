//! `list.move_item`: items to another list, section or parent, or to another place in the manual order.

use super::{items_of, named, placed, Did};
use crate::data::{known, with};
use crate::workspace::{missing, Access, Outcome};
use iris_core::actions::Args;
use iris_core::Cx;
use iris_store::lists::list::{self, List};
use iris_store::lists::section::Section;
use iris_store::lists::{item, Item, SortBy, Target};
use iris_store::refusal::{Refusal, Result};
use iris_store::short::Ids;
use iris_store::workspace::{Edit, Reader, Slot, Table};
use serde_json::{json, Value};

/// Where the call says the items go, by id.
enum Goal {
    /// The top level of this list: a section only where the list has one of the same name.
    List(String),
    /// Above all sections: of this list, or of the one the item is in.
    Above(Option<String>),
    Section(String),
    Below(String),
    /// Where the item `after` is.
    Beside(Box<Item>),
    /// Only the order changes.
    Same,
}

pub(super) fn move_items(store: &Access, args: &Args, cx: &mut Cx) -> Did {
    let list = args.text("list").map(|name| named::existing(store, cx, name, "list")).transpose()?;
    let section = args.text("section").map(|name| section(store, cx, list.as_ref(), args, name)).transpose()?;
    let zone = cx.now.time_zone().clone();
    let first = args.flag("first") == Some(true);
    if list.is_none() && section.is_none() && !first && args.flag("no_section") != Some(true) && args.text("parent").or(args.text("after")).is_none() {
        return Err(missing("list"));
    }
    let data = store.write(cx, |e| {
        let ids = items_of(e, args)?;
        let after = other(e, args, "after")?;
        let goal = goal(e, args, list.as_ref(), section.as_ref(), after.as_ref())?;
        let mut before = after.map(|item| item.id);
        for (at, id) in ids.iter().enumerate() {
            let here = |refusal: Refusal| refusal.at(&format!("ids[{at}]"));
            let refused = |error| match error {
                // it would stand behind itself
                iris_store::refusal::Error::Refused(refusal @ Refusal::Invalid { .. }) => here(refusal).into(),
                error => error,
            };
            go(e, id, &goal).map_err(refused)?;
            // several keep the order of the call
            match &before {
                Some(before) => item::reorder(e, id, Slot::After(before)).map_err(refused)?,
                None if first => item::reorder(e, id, Slot::First).map_err(refused)?,
                None => continue,
            }
            before = Some(id.clone());
        }
        let short = Ids::of(e, Table::Task)?;
        let items = ids.iter().map(|id| placed(e, &zone, &short, &item::get(e, id)?)).collect::<Result<Vec<_>>>()?;
        result(e, &ids, items, first || args.text("after").is_some())
    });
    // an item would lie below itself; the answer has its name
    let data = data.map_err(|no| if no.code == "cycle" { no.about(if args.text("parent").is_some() { "parent" } else { "after" }) } else { no })?;
    let list = data["list"].as_str().map(str::to_string);
    let titles: Vec<String> = data["items"].as_array().into_iter().flatten().filter_map(|item| item["title"].as_str().map(str::to_string)).collect();
    let spoken = super::offline::spoken(cx, &titles);
    let said = match &list {
        Some(list) => cx.messages.plural("moved", titles.len() as i64, &[("items", &spoken), ("list", list)]),
        None => cx.msg("item_changed", &[("item", &spoken)]),
    };
    Ok((said, data))
}

/// The section in the list the call names, or else in the one all its items are in.
fn section(store: &Access, cx: &Cx, list: Option<&List>, args: &Args, name: &str) -> Outcome<Section> {
    if let Some(list) = list {
        return named::section_in(store, cx, list, name, "section");
    }
    let of_items = store.read(cx, |r| {
        let mut lists = items_of(r, args)?.iter().map(|id| Ok(item::get(r, id)?.list_id)).collect::<Result<Vec<_>>>()?;
        lists.dedup();
        let all = list::all(r)?;
        Ok(if let [id] = lists.as_slice() { all.into_iter().find(|list| list.id == *id) } else { None })
    })?;
    named::section_in(store, cx, &of_items.ok_or_else(|| missing("list"))?, name, "section")
}

fn other(r: &Reader, args: &Args, field: &str) -> Result<Option<Item>> {
    let Some(id) = args.text(field) else { return Ok(None) };
    let id = Ids::of(r, Table::Task)?.find(id, field)?.to_string();
    Ok(Some(item::get(r, &id)?))
}

fn goal(r: &Reader, args: &Args, list: Option<&List>, section: Option<&Section>, after: Option<&Item>) -> Result<Goal> {
    Ok(if let Some(parent) = other(r, args, "parent")? {
        Goal::Below(parent.id)
    } else if let Some(section) = section {
        Goal::Section(section.id.clone())
    } else if args.flag("no_section") == Some(true) {
        Goal::Above(list.map(|list| list.id.clone()))
    } else if let Some(after) = after {
        Goal::Beside(Box::new(after.clone()))
    } else if let Some(list) = list {
        Goal::List(list.id.clone())
    } else {
        Goal::Same
    })
}

fn go(e: &mut Edit, id: &str, goal: &Goal) -> Result<()> {
    let own;
    let target = match goal {
        Goal::Same => return Ok(()),
        Goal::List(list) => Target::List(list),
        Goal::Above(Some(list)) => Target::AboveSections(list),
        Goal::Above(None) => {
            own = item::get(e, id)?.list_id;
            Target::AboveSections(&own)
        }
        Goal::Section(section) => Target::Section(section),
        Goal::Below(parent) => Target::Item(parent),
        Goal::Beside(after) => match (&after.parent_id, &after.section_id) {
            (Some(parent), _) => Target::Item(parent),
            (None, Some(section)) => Target::Section(section),
            (None, None) => Target::AboveSections(&after.list_id),
        },
    };
    item::move_to(e, id, target)
}

/// The items with the place each is in then. What all share stands once.
fn result(r: &Reader, ids: &[String], mut items: Vec<Value>, ordered: bool) -> Result<Value> {
    let mut lists = ids.iter().map(|id| Ok(item::get(r, id)?.list_id)).collect::<Result<Vec<_>>>()?;
    lists.dedup();
    let mut shared = json!({});
    for field in ["list", "section", "parent"] {
        let value = items[0].get(field).cloned();
        if value.is_some() && items.iter().all(|item| item.get(field) == value.as_ref()) {
            shared[field] = value.unwrap_or_default();
            items = items.into_iter().map(|item| super::items::without(item, field)).collect();
        }
    }
    let sort = match lists.as_slice() {
        [id] if ordered => list::all(r)?.into_iter().find(|list| list.id == *id).map(|list| list.sort.by),
        _ => None,
    };
    // a place that was given by hand is kept, but not seen as long as the list is sorted another way
    let sorted_by = sort.filter(|by| *by != SortBy::Manual).map(SortBy::name);
    Ok(with(shared, known(json!({"items": items, "sorted_by": sorted_by}))))
}
