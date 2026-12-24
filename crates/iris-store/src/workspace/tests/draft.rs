//! Drafts: what the tests of all their parts share, and the way from the beginning to the yes or the no.

mod back;
mod conflicts;
mod crash;
mod diff;
mod direct;
mod merged;
mod random;
mod scope;
mod start;

use super::undo::filled;
use super::*;
use crate::workspace::{BroughtBack, Draft, DraftFault, DraftNotice, DraftState, Named, OpenDraft, Scope, Why};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn begin_step(f: &Fixture) -> String {
    f.begin_step(Origin::Agent, None, "ordnen").unwrap()
}

/// A draft with one change, for a step that has done nothing else.
fn begun(f: &Fixture, change: impl FnOnce(&mut Edit) -> Result<()>) -> Draft {
    let draft = f.begin_draft(&begin_step(f), None).unwrap();
    f.open_draft(&draft.id).unwrap().edit(change).unwrap();
    draft
}

/// The same, ready for the yes.
fn previewed(f: &Fixture, change: impl FnOnce(&mut Edit) -> Result<()>) -> Draft {
    let draft = begun(f, change);
    f.freeze_draft(&draft.id).unwrap()
}

fn fault<T: std::fmt::Debug>(result: Result<T>) -> DraftFault {
    match result {
        Err(Error::Draft(fault)) => fault,
        other => panic!("no fault of a draft: {other:?}"),
    }
}

fn named(table: Table, id: &str) -> Named {
    Named { table, id: id.into(), name: id.into() }
}

fn files(f: &Fixture) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(f.dir.path().join("drafts")) else { return Vec::new() };
    let mut names: Vec<String> = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

fn file(f: &Fixture, name: &str) -> PathBuf {
    f.dir.path().join("drafts").join(name)
}

/// Puts the notes in order: a new folder, one note moved and renamed, one folder with its note deleted.
fn rebuild(e: &mut Edit) -> Result<()> {
    folder(e, "Ideen", None)?;
    set(e, Table::Note, "Idee", json!({"folder_id": "Ideen", "title": "Idee für später"}))?;
    e.delete(Table::Note, "Brüche")?;
    e.delete(Table::Folder, "Mathe")
}

/// Nothing is left of any draft, neither a row nor a file nor the step that kept what was withdrawn.
fn assert_no_trace(f: &Fixture) {
    assert_eq!(f.draft().unwrap(), None);
    assert_eq!(files(f), [""; 0]);
    let hidden: i64 = f.raw().query_row("SELECT count(*) FROM step WHERE origin = 'system'", [], |r| r.get(0)).unwrap();
    assert_eq!(hidden, 0);
    assert_sound(&f.raw());
}

#[test]
fn the_workspace_stays_as_it_is_until_the_yes_and_then_is_as_the_draft() {
    let f = filled();
    let start = picture(&f);
    let step = begin_step(&f);
    let draft = f.begin_draft(&step, None).unwrap();
    assert_eq!((draft.state, draft.revision, &draft.step_id, &draft.scope), (DraftState::Building, 0, &step, &None));
    let open = f.open_draft(&draft.id).unwrap();
    assert_eq!(picture(&open.copy), start, "it begins as a copy");
    open.edit(rebuild).unwrap();
    let result = picture(&open.copy);
    assert_eq!(search(&open.copy, Table::Note, "später"), ["Idee"], "the search knows the draft");
    assert_eq!(picture(&f), start);

    let draft = f.freeze_draft(&draft.id).unwrap();
    assert_eq!((draft.state, draft.revision), (DraftState::Previewing, 1));
    assert_eq!(f.draft().unwrap().as_ref(), Some(&draft));
    assert_eq!(picture(&f), start, "a preview is no yes");
    f.pass(60_000);
    assert!(f.commit_draft(&draft.id, 1).unwrap());
    assert_eq!(picture(&f), result);
    assert_eq!(f.step(&step).unwrap().state, State::Kept);
    assert_no_trace(&f);

    // the whole rebuild is one step: back, and there again
    let undone = f.undo(&step).unwrap();
    assert_eq!(picture(&f), start);
    f.undo(&undone.by).unwrap();
    assert_eq!(picture(&f), result);
}

#[test]
fn a_no_leaves_nothing_and_says_what_else_went() {
    let f = filled();
    let start = picture(&f);
    let step = begin_step(&f);
    f.edit(&step, |e| {
        task(e, "Brot", "Einkauf", None, None)?;
        set(e, Table::Note, "Idee", json!({"title": "Plan"}))?;
        e.delete(Table::NoteTag, &link("Idee", "eilig"))
    })
    .unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    assert_eq!(picture(&f), start, "what the step had changed is in the draft only");
    f.open_draft(&draft.id).unwrap().edit(rebuild).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    let gone = f.reject_draft(&draft.id).unwrap();
    assert_eq!(gone, [named(Table::Note, "Idee"), named(Table::Task, "Brot")]);
    assert_eq!(picture(&f), start);
    assert_no_trace(&f);
    assert!(matches!(f.step(&step), Err(Error::NoStep(_))), "a step without any change is dropped");
}

/// A timer the step has set is not in the workspace. The no does not touch it, and undo still knows it.
#[test]
fn a_no_keeps_what_the_step_did_outside() {
    let f = filled();
    let step = begin_step(&f);
    f.set_effects(&step, &json!({"timers": ["t"]})).unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.reject_draft(&draft.id).unwrap();
    assert_eq!(f.undo(&step).unwrap().step.effects, json!({"timers": ["t"]}));
}

#[test]
fn a_commit_brings_the_earlier_changes_and_the_effects_of_its_step() {
    let f = filled();
    let start = picture(&f);
    let step = begin_step(&f);
    f.set_effects(&step, &json!({"timers": ["t"]})).unwrap();
    f.edit(&step, |e| task(e, "Brot", "Einkauf", None, None)).unwrap();
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"title": "Plan"}))).unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    f.open_draft(&draft.id).unwrap().edit(|e| set(e, Table::Note, "Idee", json!({"title": "Plan B"}))).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "title"), "Plan B");
    assert_eq!(f.column(Table::Task, "Brot", "list_id"), "Einkauf");
    assert_eq!(f.undo(&step).unwrap().step.effects, json!({"timers": ["t"]}));
    assert_eq!(picture(&f), start);
}

#[test]
fn a_frozen_draft_changes_only_after_it_is_taken_up_again() {
    let f = filled();
    let draft = previewed(&f, rebuild);
    let open = f.open_draft(&draft.id).unwrap();
    let again = |open: &OpenDraft| open.edit(|e| note(e, "noch eine", None));
    assert_eq!(fault(again(&open)), DraftFault::State);
    assert_eq!(fault(f.freeze_draft(&draft.id)), DraftFault::State);

    assert_eq!(f.resume_draft(&draft.id).unwrap().state, DraftState::Building);
    assert_eq!(fault(f.commit_draft(&draft.id, 1)), DraftFault::State, "half built");
    assert_eq!(fault(f.reject_draft(&draft.id)), DraftFault::State);
    again(&open).unwrap();
    assert_eq!(f.freeze_draft(&draft.id).unwrap().revision, 2);
    assert_eq!(fault(f.commit_draft(&draft.id, 1)), DraftFault::State, "the yes was for another preview");
    f.commit_draft(&draft.id, 2).unwrap();
    assert_eq!(f.column(Table::Note, "noch eine", "title"), "noch eine");
    for gone in [f.commit_draft(&draft.id, 2).map(drop), f.reject_draft(&draft.id).map(drop), f.open_draft(&draft.id).map(drop)] {
        assert_eq!(fault(gone), DraftFault::Gone);
    }
}

#[test]
fn there_is_one_draft_at_a_time() {
    let f = filled();
    let draft = previewed(&f, rebuild);
    let step = begin_step(&f);
    f.edit(&step, |e| task(e, "Brot", "Einkauf", None, None)).unwrap();
    assert_eq!(fault(f.begin_draft(&step, None)), DraftFault::Exists);
    assert_eq!(files(&f), [format!("{}.db", draft.id)]);
    assert_eq!(f.column(Table::Task, "Brot", "title"), "Brot", "the other request keeps what it has done");
    f.commit_draft(&draft.id, 1).unwrap();
    f.begin_draft(&step, None).unwrap();
}

/// While the preview waits, its step can neither end nor be taken back, and it changes nothing beside the draft.
#[test]
fn the_step_of_a_draft_waits_with_it() {
    let f = filled();
    let draft = previewed(&f, rebuild);
    assert!(!f.end_step(&draft.step_id).unwrap());
    assert_eq!(f.step(&draft.step_id).unwrap().state, State::Open);
    assert_eq!(fault(f.undo(&draft.step_id)), DraftFault::Exists);
    assert_eq!(fault(f.edit(&draft.step_id, |e| note(e, "daneben", None))), DraftFault::Exists);
    assert!(!ids(&f, Table::Note).contains(&"daneben".into()));
    // what it does outside the workspace is recorded all the same
    f.set_effects(&draft.step_id, &json!({"timer": 1})).unwrap();
    assert_eq!(f.latest_step(Origin::Agent, 0, None).unwrap().map(|step| step.id), Some(draft.step_id.clone()));
    f.set_effects(&draft.step_id, &Value::Null).unwrap();
    assert_eq!(f.latest_step(Origin::Agent, 0, None).unwrap(), None);
    f.commit_draft(&draft.id, 1).unwrap();
}

/// "Take that back" after the yes means the rebuild, not what others did while the preview waited.
#[test]
fn after_the_yes_its_step_is_the_latest() {
    let f = filled();
    let draft = previewed(&f, rebuild);
    f.pass(1_000);
    let (between, _) = f.agent(|e| note(e, "dazwischen", None));
    f.pass(1_000);
    f.commit_draft(&draft.id, 1).unwrap();
    let latest = |since| f.latest_step(Origin::Agent, since, None).unwrap().map(|step| step.id);
    assert_eq!(latest(f.now.load(Ordering::Relaxed)), Some(draft.step_id.clone()));
    assert_eq!(latest(0), Some(draft.step_id.clone()));
    let (after, _) = f.agent(|e| note(e, "danach", None));
    assert_eq!(latest(0), Some(after.clone()));
    f.undo(&after).unwrap();
    f.undo(&draft.step_id).unwrap();
    assert_eq!(latest(0), Some(between));
}

/// Two months and more steps than undo reaches back: the draft and what it needs are still there.
#[test]
fn a_draft_waits_as_long_as_the_person_likes() {
    let f = filled();
    let step = begin_step(&f);
    f.edit(&step, |e| task(e, "Brot", "Einkauf", None, None)).unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    f.open_draft(&draft.id).unwrap().edit(rebuild).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.pass(60 * 24 * 60 * 60 * 1000);
    (0..110).for_each(|n| drop(f.user(|e| note(e, &format!("n{n}"), None))));
    let f = f.restart();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "title"), "Idee für später");
    assert_eq!(f.column(Table::Task, "Brot", "title"), "Brot");
    f.agent(|e| note(e, "danach", None));
    f.undo(&step).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "title"), "Idee");
}

/// A note is as old as its newest change, whichever of the two hands made it.
#[test]
fn the_times_are_those_of_the_changes() {
    let f = filled();
    let draft = previewed(&f, rebuild);
    let built = START + 1_000;
    f.pass(5_000);
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "modified_at"), built);
    assert_eq!(f.column(Table::Folder, "Ideen", "created_at"), built);

    let draft = previewed(&f, |e| set(e, Table::Note, "Idee", json!({"title": "Plan"})));
    f.pass(5_000);
    let (by_hand, _) = f.try_step(Origin::User, |e| set(e, Table::Note, "Idee", json!({"pinned": 1}))).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "modified_at"), built + 10_000);
    f.undo(&draft.step_id).unwrap();
    f.undo(&by_hand).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "modified_at"), built);
}

/// The search index of a long note is not rebuilt, and its text not journaled, because the note moves.
#[test]
fn a_commit_writes_one_line_per_row_and_only_what_changed() {
    let f = filled();
    let draft = begun(&f, |e| {
        folder(e, "Umweg", None)?;
        set(e, Table::Note, "Idee", json!({"folder_id": "Umweg"}))?;
        set(e, Table::Note, "Idee", json!({"title": "eins"}))
    });
    f.open_draft(&draft.id)
        .unwrap()
        .edit(|e| {
            set(e, Table::Note, "Idee", json!({"folder_id": "Mathe", "title": "zwei"}))?;
            e.delete(Table::Folder, "Umweg")?;
            // there and back is no change
            set(e, Table::Note, "Brüche", json!({"title": "x"}))?;
            set(e, Table::Note, "Brüche", json!({"title": "Brüche"}))
        })
        .unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    let raw = f.raw();
    let mut stmt = raw.prepare("SELECT row_id, after FROM journal WHERE step_id = ?1").unwrap();
    let lines = stmt.query_map([&draft.step_id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<rusqlite::Result<Vec<(String, String)>>>().unwrap();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let after: Value = serde_json::from_str(&lines[0].1).unwrap();
    let columns: BTreeSet<&str> = after.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(columns, BTreeSet::from(["folder_id", "modified_at", "position", "title"]));
}

/// What lies in a row goes before it, whatever their ids are.
#[test]
fn a_commit_deletes_from_the_inside() {
    let f = filled();
    f.user(|e| {
        folder(e, "a", None).and(folder(e, "b", Some("a"))).and(folder(e, "c", Some("b")))?;
        task(e, "d", "Einkauf", None, None).and(task(e, "e", "Einkauf", None, Some("d"))).map(drop)
    });
    let draft = previewed(&f, |e| {
        ["c", "b", "a"].into_iter().try_for_each(|id| e.delete(Table::Folder, id))?;
        e.delete(Table::Task, "e").and(e.delete(Table::Task, "d"))
    });
    f.commit_draft(&draft.id, 1).unwrap();
    assert!(!ids(&f, Table::Folder).contains(&"a".into()) && !ids(&f, Table::Task).contains(&"d".into()));
    f.undo(&draft.step_id).unwrap();
    assert_eq!(f.column(Table::Folder, "c", "parent_id"), "b");
    assert_eq!(f.column(Table::Task, "e", "parent_id"), "d");
}

/// `meta` is not journaled, so a draft must not write it. The folder for offline notes is known by an id in there.
#[test]
fn the_inbox_is_made_before_a_draft_and_outlives_its_deletion() {
    use crate::notes::inbox;
    let f = filled();
    let draft = begun(&f, |_| Ok(()));
    let open = f.open_draft(&draft.id).unwrap();
    let written = open.edit(|e| e.set_meta("inbox", "x"));
    assert_eq!(fault(written), DraftFault::Meta);
    let missing = open.try_edit(|e| inbox(e, "Eingang"));
    assert!(matches!(missing, Err(crate::refusal::Error::Store(Error::Draft(DraftFault::Meta)))), "{missing:?}");
    assert!(!picture(&open.copy).0.values().any(|row| row.get("name") == Some(&json!("Eingang"))), "half a folder");
    f.abort_draft(&draft.id).unwrap();

    // made in the workspace first, the draft finds it
    let step = begin_step(&f);
    let id = f.try_edit(&step, |e| inbox(e, "Eingang")).unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    let open = f.open_draft(&draft.id).unwrap();
    assert_eq!(open.try_edit(|e| inbox(e, "Eingang")).unwrap(), id);
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(f.column(Table::Folder, &id, "name"), "Eingang");

    // deleted in a draft, the next need makes a new one
    let draft = previewed(&f, |e| e.delete(Table::Folder, &id));
    f.commit_draft(&draft.id, 1).unwrap();
    let step = begin_step(&f);
    let new = f.try_edit(&step, |e| inbox(e, "Eingang")).unwrap();
    assert_ne!(new, id);
    assert_eq!(f.read(|r| r.meta("inbox")).unwrap(), Some(new));
}

#[test]
fn a_workspace_in_memory_has_no_drafts() {
    let ws = Workspace::in_memory().unwrap();
    let step = ws.begin_step(Origin::Agent, None, "").unwrap();
    assert!(matches!(ws.begin_draft(&step, None), Err(Error::Io(_))));
    assert_eq!(ws.draft().unwrap(), None);
}
