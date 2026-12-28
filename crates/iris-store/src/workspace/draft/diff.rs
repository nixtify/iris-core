//! What a draft makes of the workspace, as the person gets to see it before the yes: one row per folder, note, list,
//! section, item, reminder, tag or place that is another one afterwards. It is all worked out from the draft's own file.

use super::standing::{self, Standing};
use super::{changes, merged, Named, OpenDraft};
use crate::compare::{self, Comparison};
use crate::workspace::journal::{self, Entry, MODIFIED};
use crate::workspace::replay::Key;
use crate::workspace::{Error, Reader, Result, Row, Table};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// Counting the changed lines of all texts takes no longer; after that the numbers may be too high.
const COUNTING: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Diff {
    /// For every table that has rows or lost some.
    pub counts: BTreeMap<Table, Counts>,
    /// In the order of the tree as it is in the draft: a folder comes before what lies in it, the notes after the
    /// folders, then the lists with their items, at the end tags and places. A reminder stands under what it is about,
    /// one about nothing after the lists. What is gone stands where it was.
    pub rows: Vec<Change>,
    /// The reminders the step has set in the workspace already, which a no leaves there. They are not among `rows` and
    /// `counts`. Their columns say what stands there, with `state` and `snoozed_until` for one that was put off.
    pub done: Vec<Change>,
}

/// A row that moved and changed counts as both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    pub added: usize,
    pub removed: usize,
    pub merged: usize,
    pub changed: usize,
    pub moved: usize,
    pub unchanged: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub table: Table,
    pub id: String,
    pub kind: Kind,
    /// It is still there and took other notes in, but words of its own are gone, so the yes has to name it.
    pub loses: bool,
    /// Its name or title, for a row that is gone the last one before the step.
    pub title: String,
    /// What it lies in: a folder, a list, a section or an item. `None` at the top.
    pub parent: Option<(Table, String)>,
    /// The names of all it lies in, from the top.
    pub path: Vec<String>,
    /// The same before the step, if it lay in something else then.
    pub from: Option<Vec<String>>,
    /// The columns that differ, as they were and as they are. Not among them are the long text, for which there is
    /// `lines`, and where the row lies. A place is given by its name.
    pub was: Row,
    pub now: Row,
    /// The names of the tags it got and lost. A tag that is gone itself has a row of its own instead.
    pub tags_given: Vec<String>,
    pub tags_taken: Vec<String>,
    /// How many lines of its text differ, if any do; [`OpenDraft::compare`] has them.
    pub lines: Option<usize>,
}

impl Change {
    /// One that says nothing more yet.
    fn of(table: Table, id: &str, kind: Kind) -> Self {
        Self {
            table,
            id: id.to_string(),
            kind,
            loses: false,
            title: String::new(),
            parent: None,
            path: Vec::new(),
            from: None,
            was: Row::new(),
            now: Row::new(),
            tags_given: Vec::new(),
            tags_taken: Vec::new(),
            lines: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Added,
    Removed,
    /// Gone, but its words stand in this note.
    Merged { into: Named },
    /// It was there and still is. `moved` also when it only has another place among its siblings.
    Kept { changed: bool, moved: bool },
}

impl OpenDraft {
    /// What a yes would change.
    pub fn diff(&self) -> Result<Diff> {
        self.read(|r| {
            let states = States::read(r, &self.step)?;
            let gone = standing::gone(r, &self.step, &self.standing)?;
            let entries = journal::entries(r.connection(), &self.step)?;
            let lines = standing::beyond(r, &entries, changes::of(r.connection(), &entries)?, &self.standing)?;
            let added = lines.iter().filter(|line| line.table == Table::Reminder && standing::adds(line)).map(|line| line.id.as_str()).collect();
            states.diff(&self.standing, &gone, &added)
        })
    }

    /// The text of a note, or the description of an item, before the step and in the draft.
    pub fn compare(&self, table: Table, id: &str) -> Result<Comparison> {
        let (old, new) = self.read(|r| {
            let states = States::read(r, &self.step)?;
            let (old, new) = (states.old(table, id)?, r.get(table, id)?);
            if old.is_none() && new.is_none() {
                return Err(Error::NoRow { table, id: id.to_string() });
            }
            Ok((text(table, old.as_ref()).to_string(), text(table, new.as_ref()).to_string()))
        })?;
        Ok(compare::compare(&old, &new, compare::PATIENCE))
    }
}

/// The draft as it is, and what it takes to know how it was before the step.
struct States<'a> {
    reader: &'a Reader<'a>,
    lines: BTreeMap<Key, Entry>,
}

impl<'a> States<'a> {
    fn read(reader: &'a Reader<'a>, step: &str) -> Result<Self> {
        let conn = reader.connection();
        let lines = changes::of(conn, &journal::entries(conn, step)?)?;
        Ok(Self { reader, lines: lines.into_iter().map(|line| ((line.table, line.id.clone()), line)).collect() })
    }

    /// The row as it was before the step.
    fn old(&self, table: Table, id: &str) -> Result<Option<Row>> {
        let now = self.reader.get(table, id)?;
        let Some(line) = self.lines.get(&(table, id.to_string())) else { return Ok(now) };
        let Some(old) = &line.after else { return Ok(None) };
        let mut row = now.unwrap_or_default();
        row.extend(old.clone());
        Ok(Some(row))
    }

    /// The row as it is, or as it was if it is gone.
    fn last(&self, table: Table, id: &str) -> Result<Option<Row>> {
        self.reader.get(table, id)?.map_or_else(|| self.old(table, id), |row| Ok(Some(row)))
    }

    /// What a row lies in, from the top, each with its row. `state` gives the rows.
    fn above(&self, table: Table, row: &Row, state: impl Fn(&Self, Table, &str) -> Result<Option<Row>>) -> Result<Vec<(Key, Row)>> {
        let mut above = Vec::new();
        let mut next = parent(table, row);
        while let Some((table, id)) = next {
            let Some(row) = state(self, table, &id)? else { break };
            next = parent(table, &row);
            above.push(((table, id), row));
        }
        above.reverse();
        Ok(above)
    }

    /// `standing` are the reminders that are done already, `gone` those among them that the draft deletes again, and `added`
    /// those that it changes further.
    fn diff(&self, standing: &[Standing], gone: &[Named], added: &BTreeSet<&str>) -> Result<Diff> {
        let until = Instant::now() + COUNTING;
        let mut tags = self.tags()?;
        let mut rows = Vec::new();
        // a row whose tags are all that changed has no line
        let mut keys: BTreeSet<Key> = self.lines.keys().filter(|(table, _)| !is_link(*table)).chain(tags.keys()).cloned().collect();
        let mut done = Vec::new();
        for one in standing {
            if gone.iter().any(|gone| gone.id == one.id) {
                continue;
            }
            if one.stands.is_none() || !added.contains(one.id.as_str()) {
                keys.remove(&(Table::Reminder, one.id.clone()));
            }
            if one.stands.is_none() {
                continue;
            }
            done.push(self.done(one)?);
        }
        for (table, id) in keys {
            let tags = tags.remove(&(table, id.clone())).unwrap_or_default();
            rows.extend(self.change(table, id, tags, until)?);
        }
        for named in gone {
            if rows.iter().any(|(_, change)| (change.table, &change.id) == (named.table, &named.id)) {
                continue;
            }
            let change = Change { title: named.name.clone(), ..Change::of(named.table, &named.id, Kind::Removed) };
            rows.push((vec![rank(named.table, &named.id, &Row::new())], change));
        }
        let listed = rows.iter().map(|(_, change)| change).chain(&done).map(|change| (change.table, change.id.as_str())).collect();
        let mut counts = self.unchanged(&listed)?;
        for (_, change) in &rows {
            let of = counts.entry(change.table).or_default();
            match change.kind {
                Kind::Added => of.added += 1,
                Kind::Removed => of.removed += 1,
                Kind::Merged { .. } => of.merged += 1,
                Kind::Kept { changed, moved } => {
                    of.changed += usize::from(changed);
                    of.moved += usize::from(moved);
                }
            }
        }
        rows.sort_by(|(a, _), (b, _)| a.cmp(b));
        Ok(Diff { counts, rows: rows.into_iter().map(|(_, change)| change).collect(), done })
    }

    /// A reminder that stands in the workspace. It lies where the draft has what it is about, and has no path when that does
    /// not know it.
    fn done(&self, one: &Standing) -> Result<Change> {
        let here = self.reader.rows("SELECT 1 FROM reminder WHERE id = ?1", [&one.id], |r| r.get::<_, i64>(0))?.pop();
        let row = here.map(|_| self.reader.need(Table::Reminder, &one.id)).transpose()?;
        let shown = |c: &str| ![MODIFIED, "next_at"].contains(&c) && !lies(Table::Reminder, c);
        let part = |row: &Row| -> Row { row.iter().filter(|(c, _)| shown(c)).map(|(c, v)| (c.clone(), v.clone())).collect() };
        let mut change = Change::of(Table::Reminder, &one.id, Kind::Added);
        if let Some(was) = &one.was {
            (change.was, change.now) = (part(was), part(&one.now));
            change.kind = Kind::Kept { changed: true, moved: false };
        }
        // about something the draft of a part does not hold
        let Some(row) = row else { return Ok(Change { title: one.name.clone(), parent: parent(Table::Reminder, &one.now), ..change }) };
        change.title = self.name(Table::Reminder, &row)?;
        change.parent = parent(Table::Reminder, &row);
        change.path = names(&self.above(Table::Reminder, &row, Self::last)?);
        Ok(change)
    }

    /// Counts the rows that are not among `listed`, for the tables with any. In a draft of a part those it knows in full.
    fn unchanged(&self, listed: &BTreeSet<(Table, &str)>) -> Result<BTreeMap<Table, Counts>> {
        let mut counts = BTreeMap::new();
        for table in Table::ALL.into_iter().filter(|table| !is_link(*table)) {
            let ids: Vec<String> = self.reader.rows(&format!("SELECT id FROM {}", table.name()), [], |r| r.get(0))?;
            let mut unchanged = 0;
            for id in ids.iter().filter(|id| !listed.contains(&(table, id.as_str()))) {
                let outside = self.reader.partial() && super::is_outside(self.reader.connection(), table, id)?;
                unchanged += usize::from(!outside);
            }
            if unchanged > 0 {
                counts.insert(table, Counts { unchanged, ..Counts::default() });
            }
        }
        Ok(counts)
    }

    /// The names of the tags that notes and items got and lost.
    fn tags(&self) -> Result<BTreeMap<Key, Tags>> {
        let mut tags: BTreeMap<Key, Tags> = BTreeMap::new();
        for ((table, id), line) in self.lines.iter().filter(|((table, _), _)| is_link(*table)) {
            let owner = if *table == Table::NoteTag { Table::Note } else { Table::Task };
            let [owner_id, tag] = <[String; 2]>::try_from(table.key_of(id)?).expect("a link has two ends");
            let (Some(tag), Some(_)) = (self.reader.get(Table::Tag, &tag)?, self.reader.get(owner, &owner_id)?) else { continue };
            let tags = tags.entry((owner, owner_id)).or_default();
            if line.after.is_none() { &mut tags.given } else { &mut tags.taken }.push(Table::Tag.label_of(&tag));
        }
        for tags in tags.values_mut() {
            tags.given.sort_by_cached_key(|name| crate::text::natural_key(name));
            tags.taken.sort_by_cached_key(|name| crate::text::natural_key(name));
        }
        Ok(tags)
    }

    /// What the person knows a row by, now or before it was gone.
    fn name(&self, table: Table, row: &Row) -> Result<String> {
        let own = table.label_of(row);
        let Some((to, id)) = table.about(row).filter(|_| own.is_empty()) else { return Ok(own) };
        Ok(self.last(to, id)?.map(|row| to.label_of(&row)).unwrap_or_default())
    }

    /// One row of the diff and what sorts it, `None` for one that looks as before, and for a reminder that goes with
    /// what it is about.
    fn change(&self, table: Table, id: String, tags: Tags, until: Instant) -> Result<Option<(Vec<Rank>, Change)>> {
        let (old, new) = (self.old(table, &id)?, self.reader.get(table, &id)?);
        if new.is_none() && old.as_ref().map_or(Ok(false), |old| merged::goes_along(self.reader, table, old))? {
            return Ok(None);
        }
        let last = new.as_ref().or(old.as_ref()).expect("a line is about a row that is or was there");
        let above = self.above(table, last, Self::last)?;
        let path = names(&above);
        let (mut was, mut now) = (Row::new(), Row::new());
        let mut from = None;
        let kind = match (&old, &new) {
            (None, _) => Kind::Added,
            (Some(old), None) => match merged::home(self.reader, table, &id, old)? {
                Some(into) => Kind::Merged { into },
                None => Kind::Removed,
            },
            (Some(old), Some(new)) => {
                let content = |c: &&String| !["position", MODIFIED].contains(&c.as_str()) && long_text(table) != Some(c) && !lies(table, c) && !table.is_course(c);
                for column in new.keys().filter(content).filter(|c| old[*c] != new[*c]) {
                    was.insert(column.clone(), self.shown(column, &old[column], Self::old)?);
                    now.insert(column.clone(), self.shown(column, &new[column], Self::last)?);
                }
                if parent(table, old) != parent(table, new) {
                    from = Some(names(&self.above(table, old, Self::old)?));
                }
                let moved = from.is_some() || self.lines.get(&(table, id.clone())).is_some_and(|line| line.moved);
                Kind::Kept { changed: false, moved }
            }
        };
        let loses = match (&old, &new) {
            (Some(old), Some(new)) if table == Table::Note => (merged::emptied(old, new) || merged::took_in(self.reader, &id)?) && merged::home(self.reader, table, &id, old)?.is_none(),
            _ => false,
        };
        let lines = match kind {
            // where it went shows all of it
            Kind::Merged { .. } => 0,
            _ => compare::changed_lines(text(table, old.as_ref()), text(table, new.as_ref()), until),
        };
        let kind = match kind {
            Kind::Kept { moved, .. } => {
                let changed = !was.is_empty() || lines > 0 || !tags.given.is_empty() || !tags.taken.is_empty();
                if !changed && !moved {
                    return Ok(None);
                }
                Kind::Kept { changed, moved }
            }
            kind => kind,
        };
        let mut rank: Vec<Rank> = above.iter().map(|((table, id), row)| rank(*table, id, row)).collect();
        rank.push(self::rank(table, &id, last));
        let change = Change {
            table,
            kind,
            loses,
            title: self.name(table, last)?,
            parent: parent(table, last),
            path,
            from,
            was,
            now,
            tags_given: tags.given,
            tags_taken: tags.taken,
            lines: (lines > 0).then_some(lines),
            id,
        };
        Ok(Some((rank, change)))
    }

    /// A value as the person knows it: the name of a place and not its id.
    fn shown(&self, column: &str, value: &Value, state: impl Fn(&Self, Table, &str) -> Result<Option<Row>>) -> Result<Value> {
        match value.as_str() {
            Some(id) if column == "place_id" => Ok(state(self, Table::Place, id)?.map(|row| Table::Place.label_of(&row)).into()),
            _ => Ok(value.clone()),
        }
    }
}

#[derive(Default)]
struct Tags {
    given: Vec<String>,
    taken: Vec<String>,
}

fn is_link(table: Table) -> bool {
    matches!(table, Table::NoteTag | Table::TaskTag)
}

/// The column with a text of several lines.
fn long_text(table: Table) -> Option<&'static str> {
    match table {
        Table::Note => Some("body"),
        Table::Task => Some("description"),
        _ => None,
    }
}

fn text(table: Table, row: Option<&Row>) -> &str {
    long_text(table).and_then(|column| row?.get(column)?.as_str()).unwrap_or_default()
}

/// The columns that say where a row lies, the closest first.
fn places(table: Table) -> &'static [(&'static str, Table)] {
    match table {
        Table::Folder => &[("parent_id", Table::Folder)],
        Table::Note => &[("folder_id", Table::Folder)],
        Table::Section => &[("list_id", Table::List)],
        Table::Task => &[("parent_id", Table::Task), ("section_id", Table::Section), ("list_id", Table::List)],
        Table::Reminder => &[("task_id", Table::Task), ("list_id", Table::List), ("note_id", Table::Note)],
        Table::List | Table::Tag | Table::Place | Table::NoteTag | Table::TaskTag => &[],
    }
}

fn lies(table: Table, column: &str) -> bool {
    places(table).iter().any(|(c, _)| *c == column)
}

fn parent(table: Table, row: &Row) -> Option<Key> {
    places(table).iter().find_map(|(column, to)| Some((*to, row.get(*column)?.as_str()?.to_string())))
}

fn names(above: &[(Key, Row)]) -> Vec<String> {
    above.iter().map(|((table, _), row)| table.label_of(row)).collect()
}

/// What sorts the rows that lie in the same one.
type Rank = (usize, i64, String, String);

fn rank(table: Table, id: &str, row: &Row) -> Rank {
    // the items above all sections come before these
    let order = [Table::Folder, Table::Note, Table::List, Table::Reminder, Table::Task, Table::Section, Table::Tag, Table::Place];
    let number = order.iter().position(|t| *t == table).unwrap_or(order.len());
    let position = row.get("position").and_then(Value::as_i64).unwrap_or_default();
    // tags, places and reminders have no order but their names
    let name = if row.contains_key("position") { String::new() } else { crate::text::fold_name(&table.label_of(row)) };
    (number, position, name, id.to_string())
}
