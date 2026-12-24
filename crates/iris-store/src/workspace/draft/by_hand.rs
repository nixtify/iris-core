//! What the person has made of a reminder by hand while the draft is open. It counts, and the draft does not hear of it:
//! there the reminder still is as the step has left it. So the next change of the step begins with what the person sees, and
//! the yes adds to it only what is missing.

use super::scope;
use super::standing::{moved, said, stand, Standing, ABOUT};
use crate::workspace::journal::{self, MODIFIED};
use crate::workspace::table::same;
use crate::workspace::write::Writer;
use crate::workspace::{Now, Reader, Result, Row, Table};
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};

/// The columns that say when a reminder rings, without the item that some count from. They only make sense together.
const TIME: [&str; 5] = ["date", "time", "zone", "offset_min", "repeat"];

/// Whether the person has changed one of `columns`: the step has `left` the reminder so, and it `stands` so now.
fn changed(left: &Row, stands: &Row, columns: &[&str]) -> bool {
    columns.iter().any(|c| !same(&left[*c], &stands[*c]))
}

/// Takes over from `from` the columns that `wanted` names.
fn take(row: &mut Row, from: &Row, wanted: impl Fn(&str) -> bool) {
    row.extend(from.iter().filter(|(c, _)| wanted(c)).map(|(c, v)| (c.clone(), v.clone())));
}

fn is_time(column: &str) -> bool {
    TIME.contains(&column) || Table::Reminder.is_course(column)
}

/// Brings the reminders in the file of the draft to what the person has made of them in the workspace, one that they have
/// deleted is gone. Only for a look: the caller takes it back, because on the way to the yes the draft must not know it.
///
/// Returns what the step has set of each in the draft alone, so that it still waits for the yes.
pub(super) fn show(draft: &Connection, workspace: &Reader, step: &str, standing: &[Standing], now: &Now) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let entries = journal::entries(draft, step)?;
    let moved = moved(&entries);
    let mut waiting = BTreeMap::new();
    // the columns as they were before the step, `None` for a reminder that is new
    let mut was: BTreeMap<String, Option<Row>> = BTreeMap::new();
    for line in entries.into_iter().filter(|line| line.table == Table::Reminder) {
        let first = was.entry(line.id).or_insert_with(|| line.before.is_some().then(Row::new));
        if let Some(first) = first {
            for (column, value) in line.before.into_iter().flatten() {
                first.entry(column).or_insert(value);
            }
        }
    }
    let mut writer = Writer::new(draft, step);
    let reader = writer.reader();
    for id in reader.rows("SELECT id FROM reminder", [], |r| r.get::<_, String>(0))? {
        if reader.partial() && scope::is_outside(draft, Table::Reminder, &id)? {
            continue;
        }
        let set = standing.iter().find(|one| one.id == id);
        let mut left = reader.need(Table::Reminder, &id)?;
        let mut row = left.clone();
        match was.remove(&id) {
            Some(None) if set.is_none() => continue, // it waits for the yes, the person does not have it yet
            Some(Some(was)) => left.extend(was),
            _ => {}
        }
        left.extend(set.into_iter().flat_map(|one| one.now.clone()));
        let Some(stands) = workspace.get(Table::Reminder, &id)? else {
            writer.write(Table::Reminder, &id, None)?;
            continue;
        };
        waiting.insert(id.clone(), said(&row, alone(&left, &row, set), &moved));
        if changed(&left, &stands, &["title"]) {
            take(&mut row, &stands, |c| c == "title");
        }
        if changed(&left, &stands, &ABOUT) {
            take(&mut row, &stands, |c| ABOUT.contains(&c));
        }
        if changed(&left, &stands, &TIME) {
            take(&mut row, &stands, is_time);
        } else {
            take(&mut row, &stands, |c| Table::Reminder.is_course(c) && !same(&left[c], &stands[c]));
        }
        let row = stand(&reader, row, &workspace.name_of(Table::Reminder, &stands)?, now)?;
        writer.write(Table::Reminder, &id, Some(&row))?;
    }
    Ok(waiting)
}

/// The columns that differ between what the step has `left` in the workspace and the `row` in the draft. Where it has `set` a
/// fixed time there because the workspace could not count, that is the same: a due time that has moved in the draft waits.
fn alone(left: &Row, row: &Row, set: Option<&Standing>) -> BTreeSet<String> {
    let has_set_time = set.is_some_and(|one| one.now.keys().any(|c| TIME.contains(&c.as_str())));
    let fixed = has_set_time && left["offset_min"].is_null() && !row["offset_min"].is_null() && left["repeat"] == row["repeat"];
    let differs = |c: &str| c != MODIFIED && !same(&left[c], &row[c]);
    row.keys().filter(|c| differs(c) && !(fixed && is_time(c))).cloned().collect()
}

/// `there` is a reminder as the step has left it in the workspace, `row` as the draft has it, and it `stands` in the
/// workspace now. Makes the two alike where the yes has nothing to add: a name or a time that the person has given it
/// stays, instead of the name and the time of what it is about.
pub(super) fn respect(there: &mut Row, row: &mut Row, stands: &Row) {
    if changed(there, stands, &["title"]) && row["title"].is_null() {
        take(row, there, |c| c == "title");
    }
    if changed(there, stands, &TIME) && !row["offset_min"].is_null() && there["offset_min"].is_null() {
        take(row, there, is_time);
    }
    take(there, row, |c| c != MODIFIED && !Table::Reminder.is_course(c) && same(&row[c], &stands[c]));
}
