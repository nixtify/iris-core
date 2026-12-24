//! What the screens read of the lists.

use super::pieces;
use iris_store::lists::{self, contents, Due, Item, Line, List, Listing};
use iris_store::refusal::Result;
use iris_store::tags::{self, Owner};
use iris_store::workspace::Reader;
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde_json::{json, Value};

pub(super) fn overview(r: &Reader, (now, zone): (Timestamp, TimeZone)) -> Result<Value> {
    let lists = lists::overview(r, now, &zone)?;
    let line = |entry: &lists::Overview| super::with(list_json(&entry.list), "overdue", json!(entry.overdue));
    Ok(json!({"lists": lists.iter().map(line).collect::<Vec<_>>()}))
}

pub(super) fn one(r: &Reader, id: &str, (now, zone): (Timestamp, TimeZone)) -> Result<Value> {
    let Listing { list, items, sections } = contents(r, id, &zone, Some(now))?;
    let lines = |lines: &[Line]| lines.iter().map(line_json).collect::<Vec<_>>();
    let sections: Vec<Value> = sections.iter().map(|(section, of)| json!({"id": section.id, "name": section.name, "items": lines(of)})).collect();
    Ok(json!({"list": list_json(&list), "items": lines(&items), "sections": sections}))
}

pub(super) fn search(r: &Reader, text: &str, (now, zone): (Timestamp, TimeZone)) -> Result<Value> {
    let hits = lists::hits(r, text)?;
    let mut shown = Vec::new();
    for hit in &hits.first {
        let tags: Vec<String> = tags::of(r, Owner::Task, &hit.row.id)?.into_iter().map(|tag| tag.name).collect();
        shown.push(json!({
            "item": item_json(&hit.row, &tags, lists::is_overdue(&hit.row, &zone, now)),
            "list": {"id": hit.row.list_id, "name": hit.path.first()},
            "title": pieces(&hit.title),
            "found": pieces(&hit.found),
        }));
    }
    Ok(json!({"hits": shown, "total": hits.total, "left_out": hits.left_out}))
}

fn list_json(list: &List) -> Value {
    json!({
        "id": list.id, "name": list.name, "color": list.color, "sort": list.sort.by.name(), "desc": list.sort.desc,
        "open": list.open, "total": list.total, "created_at": list.created_at, "modified_at": list.modified_at,
    })
}

fn line_json(line: &Line) -> Value {
    super::with(item_json(&line.item, &line.tags, line.overdue), "depth", json!(line.depth))
}

fn item_json(item: &Item, tags: &[String], overdue: bool) -> Value {
    let content = &item.content;
    let due = |Due { date, time }: &Due| json!({"date": date, "time": time.as_ref().map(|at| &at.time), "zone": time.as_ref().map(|at| &at.zone)});
    json!({
        "id": item.id, "list_id": item.list_id, "section_id": item.section_id, "parent_id": item.parent_id,
        "title": content.title, "description": content.description, "quantity": content.quantity, "unit": content.unit,
        "remark": content.remark, "due": content.due.as_ref().map(due), "priority": content.priority, "place_id": content.place_id,
        "completed_at": item.completed_at, "tags": tags, "overdue": overdue,
        "created_at": item.created_at, "modified_at": item.modified_at,
    })
}
