//! What a list holds, in the order it is shown.

use super::due::overdue;
use super::item::Item;
use super::list::List;
use super::section::{self, Section};
use super::sort::{arrange, Sort};
use crate::refusal::Result;
use crate::text::natural_key;
use crate::workspace::{Reader, Table};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use std::collections::BTreeMap;

/// An item as a line of its list.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub item: Item,
    /// 0 at the top level, 1 for a subtask, 2 for one of those and so on.
    pub depth: usize,
    /// The names of its tags, sorted.
    pub tags: Vec<String>,
    /// Open, and due before the `now` of [`contents`]; `false` for a caller that gave none.
    pub overdue: bool,
}

/// Every item stands directly before its subtasks.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    pub list: List,
    /// The items above all sections.
    pub items: Vec<Line>,
    pub sections: Vec<(Section, Vec<Line>)>,
}

/// A list with its sections, all its items and theirs, sorted as the list says, on every level. Sections keep the order
/// a person gave them. `zone` is where the person is. `now` is for a caller that shows what is overdue.
pub fn contents(r: &Reader, list_id: &str, zone: &TimeZone, now: Option<Timestamp>) -> Result<Listing> {
    r.require_known(Table::List, Some(list_id))?;
    let list = List::load(r, list_id)?;
    let mut tags = tags(r, list_id)?;
    let (mut top, mut below) = (Siblings::new(), Siblings::new());
    for item in Item::select(r, "WHERE list_id = ?1 ORDER BY position, id", [list_id])? {
        match &item.parent_id {
            None => top.entry(item.section_id.clone()).or_default().push(item),
            parent => below.entry(parent.clone()).or_default().push(item),
        }
    }
    let mut lines = |section: Option<&String>| lines(top.remove(&section.cloned()).unwrap_or_default(), &mut below, &mut tags, list.sort, zone, now);
    let items = lines(None);
    let sections = section::all(r, list_id)?.into_iter().map(|section| {
        let lines = lines(Some(&section.id));
        (section, lines)
    });
    let sections = sections.collect();
    Ok(Listing { list, items, sections })
}

/// Items by the id of the section or the parent they share.
type Siblings = BTreeMap<Option<String>, Vec<Item>>;

/// The items of one group and all below them. Not by calling itself, because items may be nested to any depth.
fn lines(top: Vec<Item>, below: &mut Siblings, tags: &mut BTreeMap<String, Vec<String>>, sort: Sort, zone: &TimeZone, now: Option<Timestamp>) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut waiting = Vec::new();
    let push = |waiting: &mut Vec<(Item, usize)>, mut items: Vec<Item>, depth| {
        arrange(&mut items, sort, zone);
        waiting.extend(items.into_iter().rev().map(|item| (item, depth)));
    };
    push(&mut waiting, top, 0);
    while let Some((item, depth)) = waiting.pop() {
        push(&mut waiting, below.remove(&Some(item.id.clone())).unwrap_or_default(), depth + 1);
        let tags = tags.remove(&item.id).unwrap_or_default();
        let overdue = now.is_some_and(|now| overdue(item.completed_at, item.content.due.as_ref(), zone, now));
        lines.push(Line { item, depth, tags, overdue });
    }
    lines
}

/// The names of the tags of every item of a list, by the id of the item.
fn tags(r: &Reader, list_id: &str) -> Result<BTreeMap<String, Vec<String>>> {
    let sql = "SELECT task.id, tag.name FROM task JOIN task_tag ON task_tag.task_id = task.id JOIN tag ON tag.id = task_tag.tag_id
        WHERE task.list_id = ?1";
    let mut tags: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (item, name) in r.rows(sql, [list_id], |r| Ok((r.get(0)?, r.get(1)?)))? {
        tags.entry(item).or_default().push(name);
    }
    for names in tags.values_mut() {
        names.sort_by_cached_key(|name| natural_key(name));
    }
    Ok(tags)
}
