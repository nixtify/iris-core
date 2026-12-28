//! What happens in the workspace when a draft begins and ends. Each of these is one transaction, and the row of the draft
//! comes or goes in it.

use super::build::Built;
use super::fault::NAMED;
use super::notice::named;
use super::{changes, notice, record, standing, BroughtBack, Draft, DraftFault, Named, Why};
use crate::workspace::journal::{self, Entry};
use crate::workspace::replay::{self, target, Key, Replay, Times};
use crate::workspace::undo::{self, linked};
use crate::workspace::{step, Error, Now, Problem, Reader, Reason, Result, Table};
use rusqlite::Connection;
use std::collections::BTreeSet;

/// The draft's file is complete: takes what the step has changed out of the workspace, except for the reminders it has set
/// (see [`standing`]), and writes the row. What was taken out is kept in the journal, under a step of its own that has the
/// draft's id and counts as undone, so nothing else in the store takes notice of it.
pub(super) fn withdraw(tx: &Connection, id: &str, step: &str, built: &Built, now: &Now) -> Result<Draft> {
    if record::load(tx)?.is_some() {
        return Err(DraftFault::Exists.into());
    }
    step::require_open(tx, step)?;
    let lines: i64 = tx.query_row("SELECT count(*) FROM journal WHERE step_id = ?1", [step], |r| r.get(0))?;
    if lines != built.lines {
        // the step has gone on since the copy, which therefore lacks a change
        return Err(DraftFault::State.into());
    }
    let mut entries = journal::entries(tx, step)?;
    undo::require_unchanged(tx, &entries)?;
    let mut kept = changes::of(tx, &entries)?;
    let set = standing::set_by(tx, &kept)?;
    step::hide(tx, id, now.ms)?;
    // the lines go first, because the times of the rows are those of the changes that stand
    tx.execute("UPDATE journal SET step_id = ?1 WHERE step_id = ?2", [id, step])?;
    undo::take_back(tx, id, &mut entries, now, step::load(tx, step)?.at)?;
    tx.execute("DELETE FROM journal WHERE step_id = ?1", [id])?;
    standing::leave(tx, step, set, &mut kept, now)?;
    for line in &kept {
        journal::record(tx, id, line)?;
    }
    record::add(tx, id, step, built.scope.as_ref(), now.ms)
}

/// Writes the draft's changes. Returns whether "undo" is about this step from now on: it is whenever the draft had
/// changes, also when the person had made all of them themselves and there is nothing left to take back.
pub(super) fn commit(tx: &Connection, draft: &Draft, lines: &[Entry], merged: &BTreeSet<String>, now: &Now) -> Result<bool> {
    let conflicts = conflicts(tx, draft, lines, merged, now)?;
    if !conflicts.is_empty() {
        let total = conflicts.len();
        return Err(DraftFault::Conflicts { rows: conflicts.into_iter().take(NAMED).collect(), total }.into());
    }
    record::remove(tx, &draft.id)?;
    if lines.is_empty() {
        return step::end(tx, &draft.step_id, now.ms);
    }
    step::renew(tx, &draft.step_id, now.ms)?;
    step::keep(tx, &draft.step_id, now.ms)?;
    Ok(true)
}

/// Writes `lines` for the step of `draft` and returns what stands in the way, one problem per row. If there is any, the
/// caller rolls back: rows that have changed are written all the same, so that the rules are checked on the result the
/// draft wanted and nothing is reported that only follows from another conflict.
fn conflicts(tx: &Connection, draft: &Draft, lines: &[Entry], merged: &BTreeSet<String>, now: &Now) -> Result<Vec<Problem>> {
    let mut found = replay::changed(tx, lines, gone_both(lines, merged))?;
    let changed: BTreeSet<Key> = found.iter().map(|problem| (problem.table, problem.id.clone())).collect();
    let mut replay = Replay::new(tx, &draft.step_id, Times::OfTheLine, now, lines, draft.created_at)?;
    for (table, id) in &changed {
        if replay.reader().get(*table, id)?.is_none() {
            replay.leave_out(*table, id);
        }
    }
    lines.iter().try_for_each(|line| replay.put(line))?;
    let faults = replay.finish()?.into_iter().filter(|fault| !fault.follows).map(|fault| fault.problem);
    found.extend(faults.filter(|problem| !changed.contains(&(problem.table, problem.id.clone()))));

    let mut rows: Vec<Problem> = Vec::new();
    for mut problem in found {
        if let Some((owner, id, _)) = linked(problem.table, &problem.id)? {
            let name = Reader::new(tx).get(owner, &id)?.map(|row| owner.label_of(&row)).unwrap_or_default();
            problem = Problem { table: owner, id, name, ..problem };
        }
        if !rows.iter().any(|row| (row.table, &row.id) == (problem.table, &problem.id)) {
            rows.push(problem);
        }
    }
    Ok(rows)
}

/// The rows that `lines` delete.
fn deleted(lines: &[Entry]) -> BTreeSet<(Table, &str)> {
    lines.iter().filter(|line| line.before.is_none()).map(|line| (line.table, line.id.as_str())).collect()
}

/// What the draft deletes may be gone already: the person has done that part themselves. Not so a note that went into
/// another one, whose words the yes would bring back there.
fn gone_both<'a>(lines: &'a [Entry], merged: &'a BTreeSet<String>) -> impl Fn(Table, &str) -> Result<bool> + 'a {
    let gone = deleted(lines);
    move |table, id| Ok(gone.iter().any(|row| *row == (table, id)) && !(table == Table::Note && merged.contains(id)))
}

/// A tag that is deleted, and links that went with it, are no conflict when the lines want them gone as well.
fn excused<'a>(tx: &'a Connection, lines: &'a [Entry]) -> impl Fn(Table, &str) -> Result<bool> + 'a {
    let gone = deleted(lines);
    move |table, id| Ok(gone.iter().any(|row| *row == (table, id)) && undo::went_with_a_tag(tx, table, id)?)
}

/// Drops the draft and what was withdrawn for it.
pub(super) fn reject(tx: &Connection, draft: &Draft, now: i64) -> Result<Vec<Named>> {
    let lines = journal::entries(tx, &draft.id)?;
    let gone = named(tx, lines.iter().filter(|line| standing::tells(line)))?;
    record::remove(tx, &draft.id)?;
    step::end(tx, &draft.step_id, now)?;
    Ok(gone)
}

/// Drops the draft and writes what was withdrawn for it again, for the same step. Unlike a commit it takes what it can
/// get: a change that has nothing to do with a conflict elsewhere must not be lost to it.
pub(in crate::workspace) fn bring_back(tx: &Connection, draft: &Draft, now: &Now) -> Result<BroughtBack> {
    let lines = journal::entries(tx, &draft.id)?;
    let changed = replay::changed(tx, &lines, excused(tx, &lines))?;
    let mut left_out: BTreeSet<Key> = changed.into_iter().map(|problem| (problem.table, problem.id)).collect();
    loop {
        tx.execute_batch("SAVEPOINT bring_back")?;
        let mut replay = Replay::new(tx, &draft.step_id, Times::OfTheLine, now, &lines, draft.created_at)?;
        left_out.iter().for_each(|(table, id)| replay.leave_out(*table, id));
        lines.iter().try_for_each(|line| replay.put(line))?;
        let faults = replay.finish()?;
        if faults.is_empty() {
            break tx.execute_batch("RELEASE bring_back")?;
        }
        // look while they are written: a row that is not there has no list
        let culprits = faults.iter().map(|fault| culprit(tx, &lines, &fault.problem)).collect::<Result<Vec<_>>>()?;
        tx.execute_batch("ROLLBACK TO bring_back; RELEASE bring_back")?;
        let before = left_out.len();
        left_out.extend(culprits.into_iter().flatten());
        if left_out.len() == before {
            // no fault should come to this, but without it a start of the app could hang here
            left_out.extend(lines.iter().map(|line| (line.table, line.id.clone())));
        }
    }
    let told = lines.iter().filter(|line| standing::tells(line));
    let (missing, back): (Vec<&Entry>, Vec<&Entry>) = told.partition(|line| left_out.contains(&(line.table, line.id.clone())));
    let changes = BroughtBack { back: named(tx, back.into_iter())?, missing: named(tx, missing.into_iter())? };
    record::remove(tx, &draft.id)?;
    if left_out.len() < lines.len() {
        step::renew(tx, &draft.step_id, now.ms)?;
    }
    Ok(changes)
}

/// The row of `lines` that has to stay out because of `problem`: the one it is about, or else the one that row points at,
/// as when an item went to another list and the person has given it a subtask in this one.
fn culprit(tx: &Connection, lines: &[Entry], problem: &Problem) -> Result<Option<Key>> {
    let ours = |row: &Key| lines.iter().any(|line| (line.table, &line.id) == (row.0, &row.1));
    let row = (problem.table, problem.id.clone());
    let points_at = |column| Ok::<_, Error>(target(problem.table, column, Reader::new(tx).get(problem.table, &problem.id)?.as_ref()).filter(ours));
    // the time went from the item, whatever happened to the reminder
    if let (Reason::NoDueTime, Some(task)) = (&problem.reason, points_at("task_id")?) {
        return Ok(Some(task));
    }
    if ours(&row) {
        return Ok(Some(row));
    }
    let Reason::OtherList { column } = problem.reason else { return Ok(None) };
    points_at(column)
}

/// Gives a draft up without anyone who could be told now. The file stays for the caller to remove.
pub(super) fn give_up(tx: &Connection, draft: &Draft, why: Why, now: &Now) -> Result<()> {
    let changes = bring_back(tx, draft, now)?;
    notice::add(tx, why, &draft.step_id, &changes)
}

/// Gives up a draft from before a migration, in the transaction of that. It comes after the scripts, because those bring
/// the row images in the journal along, and what writes here knows the tables only as they are afterwards.
pub(in crate::workspace) fn outdated(tx: &Connection, now: &Now) -> Result<()> {
    match record::load(tx)? {
        Some(draft) => give_up(tx, &draft, Why::Outdated, now),
        None => Ok(()),
    }
}
