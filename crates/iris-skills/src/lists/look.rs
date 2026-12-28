//! The tools that only look: all lists, what is on one of them or below one item, and the search.

use super::{about_list, facts, named, placed, section_names, Did};
use crate::data::{known, with};
use crate::workspace::{count, missing, Access, Outcome};
use iris_core::actions::Args;
use iris_core::Cx;
use iris_store::lists::{self, contents, item, Item, Line, Listing};
use iris_store::refusal::Result;
use iris_store::short::Ids;
use iris_store::workspace::{Reader, Table};
use jiff::tz::TimeZone;
use serde_json::{json, Value};

/// How many lists one answer has, and how many items of a list.
const SHOWN: usize = 100;
/// How many items a search shows.
const FOUND: usize = 20;
/// How much of a description stands beside an item in its list, in characters.
const PREVIEW: usize = 80;

pub(super) fn act(store: &Access, action: &str, args: &Args, cx: &Cx) -> Option<Did> {
    let looked = match action {
        "list.lists" => overview(store, args, cx),
        "list.show" if args.text("id").is_some() => one(store, args, cx),
        "list.show" => show(store, args, cx),
        "list.search" => search(store, args, cx),
        _ => return None,
    };
    Some(looked.map(|data| (String::new(), data)))
}

/// `{"lists": [{"list", "open", "done"?, "overdue"?, "color"?, "sections"?, ...}], "more"?}`
fn overview(store: &Access, args: &Args, cx: &Cx) -> Outcome<Value> {
    let skip = count(args, "skip", 0);
    store.read(cx, |r| {
        let all = lists::overview(r, cx.now.timestamp(), cx.now.time_zone())?;
        let line = |entry: &lists::Overview| {
            let more = json!({"overdue": (entry.overdue > 0).then_some(entry.overdue), "sections": section_names(r, &entry.list.id)?});
            Ok(with(about_list(&entry.list), more))
        };
        let shown: Vec<Value> = all.iter().skip(skip).take(SHOWN).map(line).collect::<Result<_>>()?;
        let more = all.len().saturating_sub(skip + SHOWN);
        Ok(known(json!({"lists": shown, "more": (more > 0).then_some(more)})))
    })
}

/// The items of a list: those above all sections, then those of each section. The open ones, unless the call wants the
/// others too. An item stands before its subtasks, which name it as `parent`.
fn show(store: &Access, args: &Args, cx: &Cx) -> Outcome<Value> {
    let list = named::existing(store, cx, args.text("list").unwrap_or_default(), "list")?;
    let (done, skip) = (args.flag("done").unwrap_or_default(), count(args, "skip", 0));
    let zone = cx.now.time_zone();
    store.read(cx, |r| {
        let Listing { list, items, sections } = contents(r, &list.id, zone, Some(cx.now.timestamp()))?;
        let ids = Ids::of(r, Table::Task)?;
        let mut at = 0;
        let mut block = |lines: &[Line]| {
            let wanted = lines.iter().filter(|line| done || line.item.completed_at.is_none());
            let on_page = wanted.filter(|_| {
                at += 1;
                (skip + 1..=skip + SHOWN).contains(&at)
            });
            let shown: Vec<Value> = on_page.map(|line| row(zone, &ids, line)).collect();
            (!shown.is_empty()).then_some(shown)
        };
        let above = block(&items);
        // a section with nothing in it is still a place for something
        let sections: Vec<Value> = sections.iter().map(|(section, lines)| known(json!({"section": section.name, "items": block(lines)}))).collect();
        let more = at.saturating_sub(skip + SHOWN);
        let content = json!({"items": above, "sections": (!sections.is_empty()).then_some(sections), "more": (more > 0).then_some(more)});
        Ok(with(about_list(&list), content))
    })
}

fn row(zone: &TimeZone, ids: &Ids, line: &Line) -> Value {
    let description = &line.item.content.description;
    let start: String = description.chars().take(PREVIEW).collect();
    let cut = start.len() < description.len();
    let more = json!({
        "parent": line.item.parent_id.as_ref().map(|parent| ids.short(parent)),
        "overdue": line.overdue.then_some(true),
        "description": (!start.is_empty()).then_some(start),
        "description_cut": cut.then_some(true),
    });
    with(facts(zone, ids, &line.item, &line.tags), more)
}

/// One item with its whole description and everything below it, done or not.
fn one(store: &Access, args: &Args, cx: &Cx) -> Outcome<Value> {
    let zone = cx.now.time_zone();
    store.read(cx, |r| {
        let ids = Ids::of(r, Table::Task)?;
        let item = item::get(r, ids.find(args.text("id").unwrap_or_default(), "id")?)?;
        let Listing { items, sections, .. } = contents(r, &item.list_id, zone, Some(cx.now.timestamp()))?;
        let block = std::iter::once(items).chain(sections.into_iter().map(|(_, lines)| lines)).find(|lines| lines.iter().any(|line| line.item.id == item.id));
        let mut lines = block.unwrap_or_default().into_iter().skip_while(|line| line.item.id != item.id);
        let own = lines.next();
        let depth = own.as_ref().map_or(0, |line| line.depth);
        let below: Vec<Value> = lines.take_while(|line| line.depth > depth).map(|line| row(zone, &ids, &line)).collect();
        let more = json!({
            "overdue": own.is_some_and(|line| line.overdue).then_some(true),
            "description": (!item.content.description.is_empty()).then_some(&item.content.description),
            "items": (!below.is_empty()).then_some(below),
        });
        Ok(with(placed(r, zone, &ids, &item)?, more))
    })
}

/// `left_out`: short words of the query that no item has beside the longer ones, so these were found without them.
fn search(store: &Access, args: &Args, cx: &Cx) -> Outcome<Value> {
    let (query, tag) = (args.text("query"), args.text("tag").map(crate::tags::bare));
    if query.or(tag).is_none() {
        return Err(missing("query"));
    }
    let zone = cx.now.time_zone();
    let line = |r: &Reader, ids: &Ids, item: &Item, found: String| Ok(with(placed(r, zone, ids, item)?, json!({"found": (!found.is_empty()).then_some(found)})));
    store.read(cx, |r| {
        let ids = Ids::of(r, Table::Task)?;
        let (shown, total, left_out): (Result<Vec<Value>>, _, _) = match (query, tag) {
            (Some(query), tag) => {
                let hits = tag.map_or_else(|| lists::hits(r, query), |tag| lists::hits_tagged(r, query, tag))?;
                let shown = hits.first.iter().take(FOUND).map(|hit| line(r, &ids, &hit.row, hit.found.iter().map(|piece| piece.text.as_str()).collect()));
                (shown.collect(), hits.total, hits.left_out)
            }
            (None, tag) => {
                let tagged = lists::tagged(r, tag.unwrap_or_default())?;
                (tagged.iter().take(FOUND).map(|item| line(r, &ids, item, String::new())).collect(), tagged.len(), Vec::new())
            }
        };
        let shown = shown?;
        let more = total - shown.len();
        Ok(known(json!({"items": shown, "more": (more > 0).then_some(more), "left_out": (!left_out.is_empty()).then_some(left_out)})))
    })
}
