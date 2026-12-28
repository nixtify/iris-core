//! The tools that change items where they are: what stands in one, and whether it is done.

use super::{items_of, named, placed, Did, PRIORITIES};
use crate::data::{known, with};
use crate::tags::Tagging;
use crate::workspace::{missing, Access, No, Outcome};
use iris_core::actions::Args;
use iris_core::Cx;
use iris_store::lists::{contents, item, Content, Due, DueTime, Line, Listing};
use iris_store::refusal::Result;
use iris_store::short::Ids;
use iris_store::tags::Owner;
use iris_store::workspace::{Reader, Table};
use jiff::tz::TimeZone;
use serde_json::{json, Value};

/// How many items a result lists that a call changed.
const LISTED: usize = 50;
/// Empties one field of an item.
type Clear = fn(&mut Content);
/// What `clear` can empty, as the arguments are called.
const CLEARED: [(&str, Clear); 7] = [
    ("description", |c| c.description.clear()),
    ("quantity", |c| c.quantity = None),
    ("unit", |c| c.unit.clear()),
    ("remark", |c| c.remark.clear()),
    ("due_date", |c| c.due = None),
    ("due_time", |c| {
        if let Some(due) = &mut c.due {
            due.time = None;
        }
    }),
    ("priority", |c| c.priority = 0),
];

/// When the entry is due. A time goes with a day: that of the call, or the one the item has. A new day keeps the time.
pub(super) fn due_of(args: &Args, old: Option<&Due>, zone: &TimeZone) -> Outcome<Option<Due>> {
    let time = args.text("due_time").map(|time| DueTime { time: time.into(), zone: zone.iana_name().unwrap_or("UTC").into() });
    let date = args.text("due_date").or(old.map(|due| due.date.as_str()));
    match (date, time) {
        (Some(date), time) => Ok(Some(Due { date: date.into(), time: time.or_else(|| old?.time.clone()) })),
        (None, Some(_)) => Err(missing("due_date")),
        (None, None) => Ok(None),
    }
}

pub(super) fn priority(args: &Args) -> Option<i64> {
    let name = args.text("priority")?;
    PRIORITIES.iter().position(|priority| *priority == name).map(|at| at as i64 + 1)
}

/// `object` without one of its fields.
pub(super) fn without(mut object: Value, field: &str) -> Value {
    if let Some(fields) = object.as_object_mut() {
        fields.remove(field);
    }
    object
}

fn cleared((at, name): (usize, &String)) -> Outcome<Clear> {
    let field = CLEARED.iter().find(|(field, _)| field == name);
    field.map(|(_, clear)| *clear).ok_or_else(|| No::new("choice", json!({"at": format!("clear[{at}]")})))
}

/// `list.update_item`. What the call leaves out stays as it is; `clear` names what is to be empty.
pub(super) fn update(store: &Access, args: &Args, cx: &mut Cx) -> Did {
    let zone = cx.now.time_zone().clone();
    let tagging = Tagging::of(args, "add_tags", "remove_tags")?;
    let clears = args.texts("clear").iter().enumerate().map(cleared).collect::<Outcome<Vec<_>>>()?;
    let sets = ["title", "quantity", "unit", "remark", "due_date", "due_time", "priority", "description"];
    if clears.is_empty() && tagging.is_empty() && !sets.iter().any(|name| args.0.get(*name).is_some()) {
        return Err(missing("title"));
    }
    let done = store.write(cx, |e| {
        let id = Ids::of(e, Table::Task)?.find(args.text("id").unwrap_or_default(), "id")?.to_string();
        let old = item::get(e, &id)?.content;
        let mut new = old.clone();
        clears.iter().for_each(|clear| clear(&mut new));
        new.due = match due_of(args, new.due.as_ref(), &zone) {
            Ok(due) => due,
            // a refusal of the skill's own: nothing has been changed yet
            Err(no) => return Ok(Err(no)),
        };
        let texts = [("title", &mut new.title), ("unit", &mut new.unit), ("remark", &mut new.remark), ("description", &mut new.description)];
        for (name, field) in texts {
            if let Some(text) = args.text(name) {
                *field = text.into();
            }
        }
        new.quantity = args.number("quantity").or(new.quantity);
        new.priority = priority(args).unwrap_or(new.priority);
        if new != old {
            item::update(e, &id, |content| *content = new.clone())?;
        }
        let tagged = tagging.carry_out(e, Owner::Task, &id)?;
        let now = item::get(e, &id)?;
        let was = (now.content.title != old.title).then_some(&old.title);
        let data = with(placed(e, &zone, &Ids::of(e, Table::Task)?, &now)?, json!({"was": was}));
        Ok(Ok(with(data, tagged)))
    })?;
    let data = done?;
    Ok((cx.msg("item_changed", &[("item", data["title"].as_str().unwrap_or_default())]), data))
}

/// `list.check`: the items a call names, or everything on a list or in one of its sections; `done: false` opens them
/// again. What is below an item goes with it, and an open one opens what it is below.
pub(super) fn check(store: &Access, args: &Args, cx: &mut Cx) -> Did {
    let done = args.flag("done").unwrap_or(true);
    let scope = Scope::of(store, args, cx)?;
    let zone = cx.now.time_zone().clone();
    let (changed, data) = store.write(cx, |e| {
        let mut changed: Vec<String> = Vec::new();
        // what is done takes along what is below it, what is open again does not
        for id in scope.items(e, args, &zone, !done)? {
            changed.extend(if done { item::complete(e, &id)? } else { item::reopen(e, &id)? });
        }
        let ids = Ids::of(e, Table::Task)?;
        let line = |id: &String| Ok(json!({"id": ids.short(id), "title": item::get(e, id)?.content.title}));
        let items: Vec<Value> = changed.iter().take(LISTED).map(line).collect::<Result<_>>()?;
        let more = changed.len() - items.len();
        Ok((changed.len(), with(scope.facts(), json!({"done": done, "items": items, "more": (more > 0).then_some(more)}))))
    })?;
    let titles: Vec<String> = data["items"].as_array().into_iter().flatten().filter_map(|item| item["title"].as_str().map(str::to_string)).collect();
    let said = match (changed, done) {
        (0, _) => cx.msg("nothing_to_do", &[]),
        (_, false) => cx.messages.plural("reopened", changed as i64, &[("items", &super::offline::spoken(cx, &titles))]),
        _ => cx.messages.plural("checked", changed as i64, &[("items", &super::offline::spoken(cx, &titles))]),
    };
    Ok((said, data))
}

/// What a call is about that names items, or a list and maybe one of its sections.
pub(super) struct Scope {
    /// The id and the name; `None` for a call that names items.
    list: Option<(String, String)>,
    section: Option<(String, String)>,
}

impl Scope {
    pub fn of(store: &Access, args: &Args, cx: &Cx) -> Outcome<Self> {
        let Some(name) = args.text("list") else { return Ok(Self { list: None, section: None }) };
        let list = named::existing(store, cx, name, "list")?;
        let section = args.text("section").map(|name| named::section_in(store, cx, &list, name, "section")).transpose()?;
        Ok(Self { list: Some((list.id, list.name)), section: section.map(|section| (section.id, section.name)) })
    }

    /// The items that are meant, in their order; of a list those at the top, or `every` one.
    pub fn items(&self, r: &Reader, args: &Args, zone: &TimeZone, every: bool) -> Result<Vec<String>> {
        let Some((list, _)) = &self.list else { return items_of(r, args) };
        let Listing { items, sections, .. } = contents(r, list, zone, None)?;
        let sections = sections.into_iter().filter(|(section, _)| self.section.as_ref().is_none_or(|(id, _)| *id == section.id));
        let above = items.into_iter().filter(|_| self.section.is_none());
        let meant = above.chain(sections.flat_map(|(_, lines)| lines)).filter(|line: &Line| every || line.depth == 0);
        Ok(meant.map(|line| line.item.id).collect())
    }

    pub fn facts(&self) -> Value {
        known(json!({"list": self.list.as_ref().map(|(_, name)| name), "section": self.section.as_ref().map(|(_, name)| name)}))
    }
}
