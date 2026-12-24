//! What a spec or an eval puts on the lists of the workspace, and says of them: `@item "Milch" Einkauf`,
//! `= item "Milch" list=Einkauf done` and `= count item 2 list=Einkauf`.

use crate::Session;
use iris_store::lists::{contents, item, list, section, Content, Line, Listing, Sort, Target};
use iris_store::refusal::Result as Refusable;
use iris_store::workspace::{Edit, Origin};
use iris_store::Workspace;
use jiff::tz::TimeZone;

/// An item with the names of the list and the section it is in.
pub struct Placed {
    pub list: String,
    pub section: Option<String>,
    pub line: Line,
}

/// Every item, done or not, in the order the lists show them.
pub fn all(ws: &Workspace) -> Vec<Placed> {
    let all = ws.try_read(|r| {
        let mut all = Vec::new();
        for list in list::all(r)? {
            let Listing { list, items, sections } = contents(r, &list.id, &TimeZone::UTC, None)?;
            let placed = |section: Option<String>, lines: Vec<Line>| lines.into_iter().map(move |line| (section.clone(), line)).collect::<Vec<_>>();
            let sections = sections.into_iter().flat_map(|(section, lines)| placed(Some(section.name), lines));
            all.extend(placed(None, items).into_iter().chain(sections).map(|(section, line)| Placed { list: list.name.clone(), section, line }));
        }
        Ok(all)
    });
    all.expect("the workspace can be read")
}

/// Puts an item on the list and in the section of these names, which are made when they are missing.
pub fn put(e: &mut Edit, list: &str, section: &str, content: &Content, done: bool) -> Refusable<()> {
    let list = match list::find(e, list)? {
        Some(list) => list.id,
        None => list::create(e, list, "", Sort::default())?,
    };
    let section = match section::find(e, &list, section)? {
        found if section.is_empty() || found.is_some() => found.map(|section| section.id),
        _ => Some(section::create(e, &list, section)?),
    };
    let id = item::create(e, section.as_deref().map_or(Target::AboveSections(&list), Target::Section), content)?;
    if done {
        item::complete(e, &id)?;
    }
    Ok(())
}

impl Session {
    /// Puts an item on a list, as the person does on the screen.
    pub fn puts(&self, title: &str, list: &str) {
        let ws = &self.workspace;
        let step = ws.begin_step(Origin::User, None, "").expect("the workspace can be written");
        ws.try_edit(&step, |e| put(e, list, "", &Content::titled(title), false)).expect("the item fits");
        ws.end_step(&step).expect("the workspace can be written");
    }
}

/// Checks that an item called `title` is there, as `rest` says it is.
pub(crate) fn check(ws: &Workspace, title: &str, rest: &str) -> Result<(), String> {
    let all = all(ws);
    let there = || all.iter().map(|item| format!("{} on {}{}", item.line.item.content.title, item.list, if is_open(item) { "" } else { " (done)" })).collect::<Vec<_>>().join("; ");
    let mut found: Vec<&Placed> = all.iter().filter(|item| item.line.item.content.title == title).collect();
    if found.is_empty() {
        return Err(format!("no item titled {title:?}; there are: {}", there()));
    }
    for part in rest.split_whitespace() {
        match part.split_once('=') {
            Some(("list", list)) => found.retain(|item| item.list == list),
            None if part == "done" || part == "open" => found.retain(|item| is_open(item) == (part == "open")),
            _ => return Err(format!("unknown property {part:?} of an item")),
        }
        if found.is_empty() {
            return Err(format!("item {title:?} does not match {part}; there are: {}", there()));
        }
    }
    Ok(())
}

/// Counts the open ones: `2`, or `2 list=Einkauf`.
pub(crate) fn check_count(ws: &Workspace, wanted: &str) -> Result<(), String> {
    let (n, list) = wanted.split_once(" list=").map_or((wanted, None), |(n, list)| (n, Some(list)));
    let have = all(ws).iter().filter(|item| is_open(item) && list.is_none_or(|list| list == item.list)).count();
    (have.to_string() == n).then_some(()).ok_or(format!("expected {n} open items, found {have}"))
}

fn is_open(item: &Placed) -> bool {
    item.line.item.completed_at.is_none()
}
