//! The tools that change lists and sections. Each call is one change: all of it, or nothing and the reason.

use super::{about_list, named, section_names, Did};
use crate::data::{color, known, with};
use crate::workspace::{missing, Access, No, Outcome};
use iris_core::actions::Args;
use iris_core::Cx;
use iris_store::lists::list::{self, List};
use iris_store::lists::{section, Sort, SortBy};
use iris_store::refusal::{Refusal, Result};
use iris_store::workspace::{Edit, Slot};
use serde_json::{json, Value};

pub(super) fn act(store: &Access, action: &str, args: &Args, cx: &mut Cx) -> Option<Did> {
    let changed = match action {
        "list.create" => create(store, args, cx),
        "list.update" => update(store, args, cx),
        "list.add_section" => add_section(store, args, cx),
        "list.rename_section" => rename_section(store, args, cx),
        "list.move_section" => move_section(store, args, cx),
        _ => return None,
    };
    let said = |cx: &Cx, data: &Value| cx.msg(if action == "list.create" { "created" } else { "changed" }, &[("list", data["list"].as_str().unwrap_or_default())]);
    Some(changed.map(|data| (said(cx, &data), data)))
}

/// A list that is there already, if only under another word for a list, is refused: two called "Einkauf" and
/// "Einkaufsliste" could not be told apart in a sentence.
fn create(store: &Access, args: &Args, cx: &mut Cx) -> Outcome<Value> {
    let name = args.text("list").unwrap_or_default();
    if let Some(list) = named::known(store, cx, name, "list")? {
        return Err(taken(&list, "list"));
    }
    store.write(cx, |e| {
        let id = list::create(e, name, "", Sort::default())?;
        now(e, &id)
    })
    .map_err(|no| no.about("list"))
}

fn taken(list: &List, field: &str) -> No {
    No::new("name_taken", json!({"at": field, "name": list.name}))
}

fn now(e: &Edit, id: &str) -> Result<Value> {
    let list = list::all(e)?.into_iter().find(|list| list.id == id);
    Ok(about_list(&list.ok_or_else(|| Refusal::NotFound { field: "list".into(), value: String::new() })?))
}

fn update(store: &Access, args: &Args, cx: &mut Cx) -> Outcome<Value> {
    let list = named::existing(store, cx, args.text("list").unwrap_or_default(), "list")?;
    let (name, colored) = (args.text("name"), args.text("color").map(color));
    let (by, descending) = (args.text("sort_by").and_then(SortBy::from_name), args.flag("descending"));
    if name.or(colored).is_none() && by.is_none() && descending.is_none() {
        return Err(missing("name"));
    }
    // as in `create`: not the name of another list, nor one that means it
    if let Some(name) = name {
        let others: Vec<List> = store.read(cx, list::all)?.into_iter().filter(|other| other.id != list.id).collect();
        if let Some(other) = named::fitting(cx, &others, name).first() {
            return Err(taken(other, "name"));
        }
    }
    store.write(cx, |e| {
        if let Some(name) = name {
            list::rename(e, &list.id, name)?;
        }
        if let Some(color) = colored {
            list::set_color(e, &list.id, color)?;
        }
        if by.is_some() || descending.is_some() {
            // another order begins the right way around
            let desc = descending.unwrap_or(by.is_none() && list.sort.desc);
            list::set_sort(e, &list.id, Sort { by: by.unwrap_or(list.sort.by), desc })?;
        }
        let now = now(e, &list.id)?;
        let was = (now["list"] != *list.name).then_some(&list.name);
        Ok(with(now, json!({"was": was})))
    })
}

/// A section that is there already is refused, so that nobody reports it as new.
fn add_section(store: &Access, args: &Args, cx: &mut Cx) -> Outcome<Value> {
    let list = named::existing(store, cx, args.text("list").unwrap_or_default(), "list")?;
    store.write(cx, |e| {
        section::create(e, &list.id, args.text("section").unwrap_or_default())?;
        sections(e, &list, None)
    })
    .map_err(|no| no.about("section"))
}

fn rename_section(store: &Access, args: &Args, cx: &mut Cx) -> Outcome<Value> {
    let list = named::existing(store, cx, args.text("list").unwrap_or_default(), "list")?;
    let old = named::section_in(store, cx, &list, args.text("section").unwrap_or_default(), "section")?;
    store.write(cx, |e| {
        section::rename(e, &old.id, args.text("name").unwrap_or_default())?;
        sections(e, &list, Some(&old.name))
    })
}

fn move_section(store: &Access, args: &Args, cx: &mut Cx) -> Outcome<Value> {
    let list = named::existing(store, cx, args.text("list").unwrap_or_default(), "list")?;
    let moved = named::section_in(store, cx, &list, args.text("section").unwrap_or_default(), "section")?;
    let after = args.text("after").map(|name| named::section_in(store, cx, &list, name, "after")).transpose()?;
    if after.as_ref().is_some_and(|after| after.id == moved.id) {
        return Err(No::new("invalid", json!({"at": "after"})));
    }
    store.write(cx, |e| {
        section::reorder(e, &moved.id, after.as_ref().map_or(Slot::First, |after| Slot::After(&after.id)))?;
        sections(e, &list, None)
    })
}

/// The list with its sections in the order they are in then.
fn sections(e: &Edit, list: &List, was: Option<&str>) -> Result<Value> {
    Ok(known(json!({"list": list.name, "sections": section_names(e, &list.id)?, "was": was})))
}
