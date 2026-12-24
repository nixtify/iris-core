//! Deleting a list, a section or items. The user is asked first, about what the store holds then, and the yes is held to
//! that: a list that is no longer as the question said stays, and of the items only those go that are still the same.

use super::items::Scope;
use super::{named, Did};
use crate::data::{known, with};
use crate::workspace::{about, Access, No, Outcome};
use iris_core::actions::Args;
use iris_core::{Cx, Reply, Target};
use iris_store::lists::list::{self, List};
use iris_store::lists::section::{self, Section};
use iris_store::lists::{contents, item, Item, Line, Listing};
use iris_store::refusal::Result;
use iris_store::workspace::{Reader, Table};
use jiff::tz::TimeZone;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};

/// How many titles the question names.
const NAMED: usize = 10;

/// One thing that is to go, as the question tells of it.
pub(super) struct Doomed {
    id: String,
    /// Stands for everything the question was about.
    state: String,
    pub title: String,
    /// How many items go, with everything below them.
    count: usize,
}

impl Doomed {
    fn key(&self) -> String {
        json!([self.id, self.state]).to_string()
    }
}

pub(super) fn resolve(store: &Access, action: &str, args: &Args, cx: &Cx) -> Option<std::result::Result<Target, Box<Reply>>> {
    let found = match action {
        "list.delete" => a_list(store, args, cx).map(|(doomed, facts)| Target::new(vec![doomed.key()], json!({"list": doomed.title}), facts)),
        "list.delete_section" => a_section(store, args, cx).map(|(doomed, list, facts)| Target::new(vec![doomed.key()], json!({"list": list, "section": doomed.title}), facts)),
        "list.delete_items" => match some_items(store, args, cx) {
            Ok((_, doomed)) if doomed.is_empty() => return Some(Err(Box::new(Reply::done(cx.msg("nothing_to_do", &[])).with_data(json!({"deleted": 0}))))),
            Ok((scope, doomed)) => {
                let titles: Vec<&str> = doomed.iter().take(NAMED).map(|item| item.title.as_str()).collect();
                let more = doomed.len() - titles.len();
                let facts = json!({"count": count(&doomed), "items": titles, "more": (more > 0).then_some(more)});
                Ok(Target::new(doomed.iter().map(Doomed::key).collect(), scope, known(facts)))
            }
            Err(no) => Err(no),
        },
        _ => return None,
    };
    Some(found.map_err(|no| Box::new(no.reply(cx))))
}

/// Deletes what was asked about. Without a question before it, which only a test leaves out, what the arguments name.
pub(super) fn act(store: &Access, action: &str, args: &Args, cx: &mut Cx) -> Option<Did> {
    Some(match action {
        "list.delete" => delete_list(store, args, cx),
        "list.delete_section" => delete_section(store, args, cx),
        "list.delete_items" => delete_items(store, args, cx),
        _ => return None,
    })
}

fn state(of: &impl Hash) -> String {
    // only compared with another one of the same process
    let mut hasher = DefaultHasher::new();
    of.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

fn count(doomed: &[Doomed]) -> usize {
    doomed.iter().map(|item| item.count).sum()
}

fn a_list(store: &Access, args: &Args, cx: &Cx) -> Outcome<(Doomed, Value)> {
    let list = named::existing(store, cx, args.text("list").unwrap_or_default(), "list")?;
    store.read(|r| whole_list(r, &list, cx.now.time_zone()))
}

fn whole_list(r: &Reader, list: &List, zone: &TimeZone) -> Result<(Doomed, Value)> {
    let Listing { items, sections, .. } = contents(r, &list.id, zone, None)?;
    let names: Vec<&str> = sections.iter().map(|(section, _)| section.name.as_str()).collect();
    let mut lines: Vec<(&str, &str, bool)> = items.iter().chain(sections.iter().flat_map(|(_, lines)| lines)).map(brief).collect();
    lines.sort_unstable();
    let facts = known(json!({"count": lines.len(), "sections": (!names.is_empty()).then_some(names.len())}));
    let doomed = Doomed { id: list.id.clone(), state: state(&(&list.name, &names, &lines)), title: list.name.clone(), count: lines.len() };
    Ok((doomed, facts))
}

fn brief(line: &Line) -> (&str, &str, bool) {
    (&line.item.id, &line.item.content.title, line.item.completed_at.is_some())
}

/// The one id the yes was given for, with what it stood for. `None` without a question before.
fn confirmed(cx: &Cx) -> Option<String> {
    Some(cx.target()?.first().cloned().unwrap_or_default())
}

fn delete_list(store: &Access, args: &Args, cx: &mut Cx) -> Did {
    let (doomed, facts) = a_list(store, args, cx)?;
    if confirmed(cx).is_some_and(|key| key != doomed.key()) {
        return Err(No::new("changed", json!({})));
    }
    store.write(cx, |e| list::delete(e, &doomed.id, true).map(drop).map_err(about("list")))?;
    Ok((cx.msg("list_removed", &[("list", &doomed.title)]), with(json!({"list": doomed.title, "deleted": doomed.count}), without_count(facts))))
}

fn without_count(facts: Value) -> Value {
    super::items::without(facts, "count")
}

fn a_section(store: &Access, args: &Args, cx: &Cx) -> Outcome<(Doomed, String, Value)> {
    let list = named::existing(store, cx, args.text("list").unwrap_or_default(), "list")?;
    let Section { id, name, .. } = named::section_in(store, &list, args.text("section").unwrap_or_default(), "section")?;
    let listing = store.read(|r| contents(r, &list.id, cx.now.time_zone(), None))?;
    let stay = listing.sections.iter().find(|(section, _)| section.id == id).map_or(0, |(_, lines)| lines.len());
    let doomed = Doomed { state: state(&(&list.name, &name)), id, title: name, count: 0 };
    Ok((doomed, list.name, json!({"items_stay": stay})))
}

/// The items of the section stay in the list, so the yes holds whatever is in it.
fn delete_section(store: &Access, args: &Args, cx: &mut Cx) -> Did {
    let (doomed, list, facts) = a_section(store, args, cx)?;
    if confirmed(cx).is_some_and(|key| key != doomed.key()) {
        return Err(No::new("changed", json!({})));
    }
    store.write(cx, |e| section::delete(e, &doomed.id).map(drop).map_err(about("section")))?;
    Ok((cx.msg("changed", &[("list", &list)]), with(json!({"list": list, "section": doomed.title}), facts)))
}

/// What the call names, and the items it is about.
fn some_items(store: &Access, args: &Args, cx: &Cx) -> Outcome<(Value, Vec<Doomed>)> {
    let scope = Scope::of(store, args, cx)?;
    let only_done = args.flag("only_done") == Some(true);
    let doomed = store.read(|r| {
        // below an open item there may be some that are done
        let mut items = scope.items(r, args, cx.now.time_zone(), only_done)?.iter().map(|id| item::get(r, id)).collect::<Result<Vec<_>>>()?;
        items.retain(|item| !only_done || item.completed_at.is_some());
        let ids = topmost(r, &items)?;
        ids.iter().map(|id| an_item(r, id)).collect::<Result<Vec<_>>>()
    })?;
    Ok((scope.facts(), doomed))
}

/// The ids of those that do not go with another one anyway, because they are below it.
fn topmost(r: &Reader, items: &[Item]) -> Result<Vec<String>> {
    let mut below = BTreeSet::new();
    for item in items {
        below.extend(item::below(r, &item.id)?);
    }
    Ok(items.iter().filter(|item| !below.contains(&item.id)).map(|item| item.id.clone()).collect())
}

fn an_item(r: &Reader, id: &str) -> Result<Doomed> {
    let item = item::get(r, id)?;
    let below = item::below(r, id)?;
    let below = below.iter().map(|id| Ok((id.clone(), item::get(r, id)?.content.title))).collect::<Result<Vec<_>>>()?;
    let own = (&item.content.title, &item.list_id, item.completed_at.is_some(), &below);
    Ok(Doomed { id: id.into(), state: state(&own), count: 1 + below.len(), title: item.content.title })
}

/// Deletes the items of the question that are still as they were. What came since then was not in it, and stays.
fn delete_items(store: &Access, args: &Args, cx: &mut Cx) -> Did {
    let asked: Vec<String> = match cx.target() {
        Some(keys) => keys.to_vec(),
        None => some_items(store, args, cx)?.1.iter().map(Doomed::key).collect(),
    };
    let scope = Scope::of(store, args, cx)?.facts();
    let (gone, there) = those(store, cx, &asked)?;
    if gone.is_empty() && !asked.is_empty() {
        return Err(No::new(if there > 0 { "changed" } else { "not_found" }, json!({})));
    }
    let titles: Vec<String> = gone.iter().map(|item| item.title.clone()).collect();
    let kept = there - gone.len();
    let facts = json!({"deleted": count(&gone), "items": titles.iter().take(NAMED).collect::<Vec<_>>(), "changed_meanwhile": (kept > 0).then_some(kept)});
    let said = cx.messages.plural("removed", titles.len() as i64, &[("items", &super::offline::spoken(cx, &titles))]);
    Ok((said, with(scope, facts)))
}

/// What stands for these items in the state of a question, and how many go with everything below them.
pub(super) fn keys<'a>(store: &Access, ids: impl Iterator<Item = &'a String>) -> Outcome<(Vec<String>, usize)> {
    let ids: Vec<&String> = ids.collect();
    store.read(|r| {
        let items = ids.iter().map(|id| item::get(r, id)).collect::<Result<Vec<_>>>()?;
        let doomed = topmost(r, &items)?.iter().map(|id| an_item(r, id)).collect::<Result<Vec<_>>>()?;
        Ok((doomed.iter().map(Doomed::key).collect(), count(&doomed)))
    })
}

/// Deletes the items of these [`Doomed::key`]s that are still as they were. Returns them, and how many of all are there.
pub(super) fn those(store: &Access, cx: &mut Cx, asked: &[String]) -> Outcome<(Vec<Doomed>, usize)> {
    let asked: Vec<(String, String)> = asked.iter().filter_map(|key| serde_json::from_str(key).ok()).collect();
    store.write(cx, |e| {
        let (mut same, mut there) = (Vec::new(), 0);
        for (id, state) in &asked {
            // it may have gone since, by hand or below another one
            if e.get(Table::Task, id)?.is_some() {
                there += 1;
                let now = an_item(e, id)?;
                same.extend((now.state == *state).then_some(now));
            }
        }
        let ids: Vec<&str> = same.iter().map(|item| item.id.as_str()).collect();
        item::delete(e, &ids, true)?;
        Ok((same, there))
    })
}
