//! Lists in the core's own workspace (`iris-store`): the tools of the module `list`, and the sentences that work without a
//! language model.

mod add;
mod card;
mod delete;
mod items;
mod look;
mod moves;
mod named;
mod offline;
mod write;

use crate::data::known;
use crate::workspace::{Access, Outcome};
use iris_core::actions::Args;
use iris_core::{Card, Cx, Reply, Skill, Target};
use iris_store::lists::list::List;
use iris_store::lists::{section, section_of, Due, Item, SortBy};
use iris_store::refusal;
use iris_store::short::Ids;
use iris_store::tags::{self, Owner};
use iris_store::workspace::{Reader, Table};
use iris_store::Workspace;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde_json::{json, Value};
use std::sync::Arc;

/// For how long the list talked about last is meant when none is named.
const RECENT_MS: i64 = 600_000;
/// The names of the priorities 1 to 3; 0 is none.
const PRIORITIES: [&str; 3] = ["low", "medium", "high"];

/// Without a workspace every request is answered with `unavailable`: there is no second place lists could go to.
#[derive(Default)]
pub struct Lists(Access);

impl Lists {
    pub fn over(workspace: Arc<Workspace>) -> Self {
        Self(Access(Some(workspace)))
    }
}

/// What a tool has done: the sentence for the user, empty when it only looked, because the model writes the answer, and
/// the facts for the model.
type Did = Outcome<(String, Value)>;

impl Skill for Lists {
    fn manifest(&self) -> &'static str {
        include_str!("../data/lists/skill.toml")
    }

    fn language(&self, code: &str) -> Option<&'static str> {
        match code {
            "de" => Some(include_str!("../data/lists/de.toml")),
            "en" => Some(include_str!("../data/lists/en.toml")),
            _ => None,
        }
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        let store = &self.0;
        let done = look::act(store, action, args, cx)
            .or_else(|| write::act(store, action, args, cx))
            .or_else(|| match action {
                "list.add" => Some(add::add(store, args, cx)),
                "list.update_item" => Some(items::update(store, args, cx)),
                "list.check" => Some(items::check(store, args, cx)),
                "list.move_item" => Some(moves::move_items(store, args, cx)),
                _ => delete::act(store, action, args, cx),
            })?;
        Some(match done {
            Ok((said, data)) => {
                // "und noch Käse" then goes to the same list
                if let Some(list) = data["list"].as_str() {
                    cx.remember("list", list);
                }
                let card = drawn(store, action, args, &data, cx);
                let reply = Reply::done(said).with_data(data);
                match card {
                    Some(card) => reply.with_card(card),
                    None => reply,
                }
            }
            Err(no) => no.reply(cx),
        })
    }

    fn resolve(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Result<Target, Box<Reply>>> {
        delete::resolve(&self.0, action, args, cx)
    }

    fn handle(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        offline::handle(&self.0, intent, cx).unwrap_or_else(|no| Some(no.reply(cx)))
    }

    fn guess(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        offline::guess(&self.0, intent, cx).unwrap_or_else(|no| Some(no.reply(cx)))
    }
}

/// The list itself, for the phone to draw, where a call was about all of one. What was asked for is done by then, so a
/// store that cannot be read only leaves out the card.
fn drawn(store: &Access, action: &str, args: &Args, data: &Value, cx: &Cx) -> Option<Card> {
    let whole = action == "list.add" || action == "list.show" && args.text("id").is_none();
    let done = action == "list.show" && args.flag("done") == Some(true);
    data["list"].as_str().filter(|_| whole).and_then(|list| card::of_list(store, list, done, cx).ok().flatten())
}

/// An item as every tool names it: its short id, its title and what is set of the rest, without the description.
fn facts(zone: &TimeZone, ids: &Ids, item: &Item, tags: &[String]) -> Value {
    let content = &item.content;
    let text = |text: &str| (!text.is_empty()).then(|| text.to_string());
    known(json!({
        "id": ids.short(&item.id),
        "title": content.title,
        "done": item.completed_at.is_some().then_some(true),
        "quantity": content.quantity.map(number),
        "unit": text(&content.unit),
        "remark": text(&content.remark),
        "due": content.due.as_ref().map(|due| local(due, zone)),
        "priority": usize::try_from(content.priority - 1).ok().and_then(|at| PRIORITIES.get(at)),
        "tags": (!tags.is_empty()).then_some(tags),
    }))
}

/// The same with its list and its section.
fn placed(r: &Reader, zone: &TimeZone, ids: &Ids, item: &Item) -> refusal::Result<Value> {
    let tags: Vec<String> = tags::of(r, Owner::Task, &item.id)?.into_iter().map(|tag| tag.name).collect();
    let list = r.need(Table::List, &item.list_id)?["name"].clone();
    let parent = item.parent_id.as_ref().map(|parent| ids.short(parent));
    let place = json!({"list": list, "section": section_of(r, &item.id)?.map(|section| section.name), "parent": parent});
    Ok(crate::data::with(facts(zone, ids, item, tags.as_slice()), place))
}

/// `2` and not `2.0`.
fn number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 1e15 { json!(value as i64) } else { json!(value) }
}

/// A day, or the day and the time on the user's clock: `2026-11-19T16:00`.
fn local(due: &Due, zone: &TimeZone) -> String {
    let Some(at) = &due.time else { return due.date.clone() };
    let here = || {
        let written = due.date.parse::<Date>().ok()?.to_datetime(at.time.parse().ok()?);
        let there = written.to_zoned(TimeZone::get(&at.zone).ok()?).ok()?;
        Some(there.with_time_zone(zone.clone()).strftime("%Y-%m-%dT%H:%M").to_string())
    };
    here().unwrap_or_else(|| format!("{}T{}", due.date, at.time))
}

/// A list as the tools name it: how much is open, and what is set of the rest.
fn about_list(list: &List) -> Value {
    let done = list.total - list.open;
    let sorted = list.sort.by != SortBy::Manual;
    known(json!({
        "list": list.name,
        "open": list.open,
        "done": (done > 0).then_some(done),
        "color": (!list.color.is_empty()).then_some(&list.color),
        "sorted_by": sorted.then(|| list.sort.by.name()),
        "descending": list.sort.desc.then_some(true),
    }))
}

/// The names of a list's sections in their order, `None` when it has none.
fn section_names(r: &Reader, list_id: &str) -> refusal::Result<Option<Vec<String>>> {
    let names: Vec<String> = section::all(r, list_id)?.into_iter().map(|section| section.name).collect();
    Ok((!names.is_empty()).then_some(names))
}

/// The items a call names in `ids`, each once.
fn items_of(r: &Reader, args: &Args) -> refusal::Result<Vec<String>> {
    let known = Ids::of(r, Table::Task)?;
    let mut found: Vec<String> = Vec::new();
    for (at, id) in args.texts("ids").iter().enumerate() {
        let id = known.find(id, &format!("ids[{at}]"))?;
        if !found.iter().any(|other| other == id) {
            found.push(id.to_string());
        }
    }
    Ok(found)
}
