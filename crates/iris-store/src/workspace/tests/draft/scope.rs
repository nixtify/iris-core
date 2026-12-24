//! A workspace too large to be copied: the draft holds one folder or one list, and says no to the rest.

use super::*;
use crate::{lists, notes, tags};
use jiff::tz::TimeZone;

/// `filled()` with a second folder full of text and a second list, and a limit that leaves room for one part only.
fn large() -> Fixture {
    let mut f = filled();
    let text = "Hafermilch ".repeat(500);
    f.user(|e| {
        folder(e, "Archiv", None)?;
        e.insert(Table::Note, row(json!({"id": "alt", "folder_id": "Archiv", "title": "alt", "body": text})))?;
        e.insert(Table::NoteTag, row(json!({"note_id": "alt", "tag_id": "eilig"})))?;
        list(e, "Baumarkt")?;
        section(e, "Aldi 2", "Baumarkt")?;
        e.insert(Table::Task, row(json!({"id": "Dübel", "list_id": "Baumarkt", "title": "Dübel", "description": text})))
    });
    f.ws.limits.data = 5_000;
    f
}

fn begin(f: &Fixture, step: &str, scope: Scope) -> (Draft, OpenDraft) {
    let draft = f.begin_draft(step, Some(&scope)).unwrap();
    assert_eq!(draft.scope, Some(scope));
    let open = f.open_draft(&draft.id).unwrap();
    (draft, open)
}

fn ids_in(open: &OpenDraft, table: Table) -> Vec<String> {
    ids(&open.copy, table)
}

#[test]
fn a_draft_of_a_folder_holds_what_is_below_it() {
    let f = large();
    let (draft, open) = begin(&f, &begin_step(&f), Scope::Folder("Schule".into()));
    assert_eq!(ids_in(&open, Table::Note), ["Brüche"]);
    assert_eq!(ids_in(&open, Table::Task), [""; 0]);
    let names = |table| {
        let mut ids = ids_in(&open, table);
        ids.sort();
        ids
    };
    assert_eq!((names(Table::Folder), names(Table::List)), (vec!["Archiv".into(), "Mathe".into(), "Schule".into()], vec!["Baumarkt".into(), "Einkauf".into()]));

    // into another folder it can move, behind what the draft cannot see there
    open.edit(|e| set(e, Table::Note, "Brüche", json!({"folder_id": "Archiv", "title": "Bruchrechnung"}))).unwrap();
    open.edit(|e| note(e, "noch eine", Some("Archiv")).and(e.delete(Table::Folder, "Mathe"))).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(picture(&f).1["note folder_id=\"Archiv\""], ["alt", "Brüche", "noch eine"]);
    assert_no_trace(&f);
    f.undo(&draft.step_id).unwrap();
    assert_eq!(f.column(Table::Note, "Brüche", "folder_id"), "Mathe");
}

/// The notes in no folder are no part that a draft could hold, so it never knows them all.
#[test]
fn a_note_that_leaves_every_folder_goes_behind_the_others() {
    let f = large();
    let (draft, open) = begin(&f, &begin_step(&f), Scope::Folder("Schule".into()));
    open.edit(|e| set(e, Table::Note, "Brüche", json!({"folder_id": null}))).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(picture(&f).1["note folder_id=null"], ["Idee", "Brüche"]);
}

/// It cannot say of a folder it does not know that nothing changed in there.
#[test]
fn the_diff_counts_only_what_the_draft_knows() {
    let f = large();
    let (_, open) = begin(&f, &begin_step(&f), Scope::Folder("Schule".into()));
    open.edit(|e| set(e, Table::Note, "Brüche", json!({"folder_id": "Archiv"})).and(set(e, Table::Folder, "Schule", json!({"name": "Uni"})))).unwrap();
    let diff = open.diff().unwrap();
    let rows: Vec<_> = diff.rows.iter().map(|row| (row.id.as_str(), &row.path[..], row.from.clone())).collect();
    // the folder has its new name everywhere, except in what was
    let expected: [(&str, &[String], _); 2] = [("Schule", &[], None), ("Brüche", &["Archiv".into()], Some(vec!["Schule".into(), "Mathe".into()]))];
    assert_eq!(rows, expected);
    let unchanged: Vec<_> = diff.counts.iter().map(|(table, counts)| (*table, counts.unchanged)).collect();
    assert_eq!(unchanged, [(Table::Folder, 1), (Table::Note, 0)]);
}

#[test]
fn the_diff_has_what_the_step_did_outside_before_the_draft() {
    let f = large();
    let step = begin_step(&f);
    f.try_edit(&step, |e| {
        tags::remove(e, tags::Owner::Task, "Milch", "Eilig")?;
        Ok(set(e, Table::Folder, "Archiv", json!({"name": "Ablage"}))?)
    })
    .unwrap();
    let (_, open) = begin(&f, &step, Scope::Folder("Schule".into()));
    let diff = open.diff().unwrap();
    assert_eq!(diff.rows.iter().map(|row| row.title.as_str()).collect::<Vec<_>>(), ["Ablage", "Milch"]);
    let counts: Vec<_> = diff.counts.iter().map(|(table, counts)| (*table, counts.changed, counts.unchanged)).collect();
    assert_eq!(counts, [(Table::Folder, 1, 2), (Table::Note, 0, 1), (Table::Task, 1, 0)]);
}

#[test]
fn a_draft_of_a_list_holds_its_items() {
    let f = large();
    let (draft, open) = begin(&f, &begin_step(&f), Scope::List("Einkauf".into()));
    let mut items = ids_in(&open, Table::Task);
    items.sort();
    assert_eq!((items, ids_in(&open, Table::Note)), (vec!["Dose".into(), "Milch".into()], vec![]));
    open.try_edit(|e| lists::item::move_to(e, "Milch", lists::Target::Section("Aldi 2"))).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(["Milch", "Dose"].map(|id| f.column(Table::Task, id, "list_id")), ["Baumarkt", "Baumarkt"]);
}

/// What the step had sorted outside the part before the draft began is still sorted after the yes, and gone after the undo.
#[test]
fn an_order_from_before_the_draft_stays_outside_its_part() {
    let mut f = large();
    f.user(|e| {
        for id in ["i1", "i2", "i3"] {
            task(e, id, "Baumarkt", None, None)?;
            task(e, &format!("{id} unter"), "Baumarkt", None, Some("Dübel"))?;
            note(e, &format!("{id} Notiz"), Some("Archiv"))?;
        }
        section(e, "Aldi 3", "Baumarkt").map(drop)
    });
    let step = begin_step(&f);
    let start = picture(&f);
    f.edit(&step, |e| {
        e.reorder(Table::Task, "i3", Slot::First)?;
        e.reorder(Table::Task, "i3 unter", Slot::After("i1 unter"))?;
        e.reorder(Table::Note, "i3 Notiz", Slot::First)?;
        e.reorder(Table::Note, "i2 Notiz", Slot::After("alt"))?;
        // from the part to a place in the middle, and then the draft goes on with one of them
        set(e, Table::Note, "Idee", json!({"folder_id": "Archiv"}))?;
        e.reorder(Table::Note, "Idee", Slot::After("alt"))?;
        e.reorder(Table::Section, "Aldi 3", Slot::First)
    })
    .unwrap();
    let before = picture(&f);
    f.ws.limits.data = 12_000;
    let (draft, open) = begin(&f, &step, Scope::Folder("Schule".into()));
    open.edit(|e| set(e, Table::Note, "Brüche", json!({"title": "x"}))).unwrap();
    open.edit(|e| set(e, Table::Note, "i3 Notiz", json!({"folder_id": "Mathe"}))).unwrap();
    open.edit(|e| set(e, Table::Note, "i3 Notiz", json!({"folder_id": "Archiv"}))).unwrap();
    // in front of one it knows, a place is meant
    open.edit(|e| set(e, Table::Note, "Brüche", json!({"folder_id": "Archiv"})).and(e.reorder(Table::Note, "Brüche", Slot::After("Idee")))).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    let mut wanted = before.1.clone();
    let archive = wanted.get_mut("note folder_id=\"Archiv\"").unwrap();
    assert_eq!(*archive, ["i3 Notiz", "alt", "Idee", "i2 Notiz", "i1 Notiz"]);
    *archive = ["alt", "Idee", "Brüche", "i2 Notiz", "i1 Notiz", "i3 Notiz"].map(String::from).into();
    wanted.remove("note folder_id=\"Mathe\"");
    assert_eq!(picture(&f).1, wanted);
    f.undo(&step).unwrap();
    assert_eq!(picture(&f), start);
}

/// The item comes before what lies in it, also when the draft has moved only the item.
#[test]
fn a_new_item_moves_with_its_subtask_outside_the_part() {
    let f = large();
    let step = begin_step(&f);
    f.edit(&step, |e| task(e, "neu", "Baumarkt", None, None).and(task(e, "darunter", "Baumarkt", None, Some("neu")))).unwrap();
    let (draft, open) = begin(&f, &step, Scope::Folder("Schule".into()));
    open.edit(|e| set(e, Table::Task, "neu", json!({"section_id": "Aldi 2"}))).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(["section_id", "list_id"].map(|c| f.column(Table::Task, "neu", c)), ["Aldi 2", "Baumarkt"]);
    assert_eq!(f.column(Table::Task, "darunter", "parent_id"), "neu");
}

/// Below an item of the part everything is known, so the first place there is the first.
#[test]
fn subtasks_in_the_part_go_where_the_draft_put_them() {
    let f = large();
    f.user(|e| task(e, "Glas", "Einkauf", None, Some("Milch")));
    let (draft, open) = begin(&f, &begin_step(&f), Scope::List("Einkauf".into()));
    open.edit(|e| e.reorder(Table::Task, "Glas", Slot::First)).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(picture(&f).1["task parent_id=\"Milch\""], ["Glas", "Dose"]);
}

#[test]
fn everything_outside_is_refused_and_not_shown_as_empty() {
    let f = large();
    let (_, open) = begin(&f, &begin_step(&f), Scope::Folder("Schule".into()));
    type Call<'a> = &'a dyn Fn(&mut Edit) -> Result<()>;
    let calls: [Call; 13] = [
        &|e| e.need(Table::Note, "alt").map(drop),
        &|e| e.get(Table::Task, "Milch").map(drop),
        &|e| set(e, Table::Note, "alt", json!({"title": "x"})),
        &|e| set(e, Table::Folder, "Archiv", json!({"name": "x"})),
        &|e| set(e, Table::List, "Einkauf", json!({"name": "x"})),
        &|e| e.reorder(Table::Folder, "Archiv", Slot::Last),
        &|e| e.reorder(Table::Note, "Brüche", Slot::After("alt")),
        &|e| e.delete(Table::Folder, "Archiv"),
        &|e| e.delete(Table::List, "Einkauf"),
        &|e| e.delete(Table::Section, "Aldi"),
        &|e| e.delete(Table::Tag, "eilig"),
        &|e| e.delete(Table::Place, "p"),
        &|e| e.insert(Table::NoteTag, row(json!({"note_id": "alt", "tag_id": "eilig"}))).map(drop),
    ];
    for (n, call) in calls.into_iter().enumerate() {
        assert_eq!(fault(open.edit(call)), DraftFault::Scope, "call {n}");
    }
    let sort = notes::Sort::default();
    let outside = |result: crate::refusal::Result<()>| matches!(result, Err(crate::refusal::Error::Store(Error::Draft(DraftFault::Scope))));
    for folder in [None, Some("Archiv")] {
        assert!(outside(open.try_read(|r| notes::contents(r, folder, sort).map(drop))), "{folder:?}");
        assert!(outside(open.try_read(|r| notes::names(r, folder, sort).map(drop))), "{folder:?}");
    }
    assert!(outside(open.try_read(|r| lists::contents(r, "Einkauf", &TimeZone::UTC, None).map(drop))));
    assert_eq!(open.try_read(|r| notes::contents(r, Some("Mathe"), sort)).unwrap().notes.len(), 1);
    assert!(outside(open.try_read(|r| lists::item::get(r, "Milch").map(drop))));
    assert!(outside(open.try_read(|r| notes::tagged(r, "Eilig").map(drop))));
    assert!(outside(open.try_read(|r| tags::holders(r, tags::Owner::Note, "eilig").map(drop))));
    // what is nowhere is still just that
    assert!(matches!(open.try_read(|r| lists::item::get(r, "gibt es nicht")), Err(crate::refusal::Error::Refused(_))));
    assert!(matches!(open.read(|r| r.need(Table::Note, "gibt es nicht")), Err(Error::NoRow { .. })));
}

/// The step has written bread on a list and made a folder before it came to the notes. Both are in the draft.
#[test]
fn what_the_step_did_before_goes_along() {
    let f = large();
    let step = begin_step(&f);
    f.edit(&step, |e| {
        task(e, "Brot", "Einkauf", None, Some("Dose"))?;
        folder(e, "neu", None)?;
        set(e, Table::Note, "Idee", json!({"folder_id": "neu"}))
    })
    .unwrap();
    let before = picture(&f);
    let (draft, open) = begin(&f, &step, Scope::Folder("Schule".into()));
    open.edit(|e| {
        set(e, Table::Note, "Idee", json!({"title": "Plan"}))?;
        set(e, Table::Folder, "neu", json!({"name": "Ideen"}))
    })
    .unwrap();
    assert_sound(&open.copy.lock());
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(f.column(Table::Folder, "neu", "name"), "Ideen");
    assert_eq!(f.column(Table::Note, "Idee", "title"), "Plan");
    assert_eq!(picture(&f).1, before.1);
}

#[test]
fn without_a_part_that_fits_there_is_no_draft() {
    let mut f = large();
    let step = begin_step(&f);
    assert_eq!(fault(f.begin_draft(&step, None)), DraftFault::TooLarge);
    assert_eq!(fault(f.begin_draft(&step, Some(&Scope::Folder("Archiv".into())))), DraftFault::TooLarge);
    assert!(matches!(f.begin_draft(&step, Some(&Scope::List("weg".into()))), Err(Error::NoRow { table: Table::List, .. })));
    assert_no_trace(&f);
    f.ws.limits.data = 100_000;
    assert_eq!(f.begin_draft(&step, Some(&Scope::Folder("Schule".into()))).unwrap().scope, None, "all of it when it fits");
}

fn reminder(e: &mut Edit, id: &str, about: Value) -> Result<String> {
    let mut new = row(json!({"id": id, "title": id, "date": "2027-02-01", "time": "18:00", "zone": "Europe/Berlin", "repeat": ""}));
    new.extend(row(about));
    e.insert(Table::Reminder, new)
}

/// The reminders of what is in the part come along, with those of the lists and those about nothing, which every draft
/// knows. The others stay where they are, and it says so when asked for one.
#[test]
fn a_draft_of_a_part_holds_the_reminders_of_that_part() {
    let f = large();
    f.user(|e| {
        reminder(e, "zu Brüche", json!({"note_id": "Brüche"}))?;
        reminder(e, "zu alt", json!({"note_id": "alt"}))?;
        reminder(e, "zu Milch", json!({"task_id": "Milch"}))?;
        reminder(e, "zu Dübel", json!({"task_id": "Dübel"}))?;
        reminder(e, "zu Einkauf", json!({"list_id": "Einkauf"}))?;
        reminder(e, "Müll", json!({}))
    });
    let start = picture(&f);
    let held = |open: &OpenDraft| ids_by_name(&open.copy);
    let always = ["Müll", "zu Einkauf"];

    let (draft, open) = begin(&f, &begin_step(&f), Scope::List("Einkauf".into()));
    assert_eq!(held(&open), [&always[..], &["zu Milch"]].concat());
    assert_eq!(open.diff().unwrap().counts[&Table::Reminder].unchanged, 3);
    f.abort_draft(&draft.id).unwrap();

    let (draft, open) = begin(&f, &begin_step(&f), Scope::Folder("Schule".into()));
    assert_eq!(held(&open), ["Müll", "zu Brüche", "zu Einkauf"]);
    assert_eq!(fault(open.read(|r| r.get(Table::Reminder, "zu alt"))), DraftFault::Scope);
    open.try_edit(|e| notes::note::delete(e, "Brüche")).unwrap();
    open.edit(|e| e.delete(Table::Reminder, "Müll")).unwrap();
    assert_eq!(open.deletions().unwrap().iter().map(|named| named.name.as_str()).collect::<BTreeSet<_>>(), BTreeSet::from(["Brüche", "Müll"]));
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(ids_by_name(&f), ["zu Dübel", "zu Einkauf", "zu Milch", "zu alt"]);
    f.undo(&draft.step_id).unwrap();
    assert_eq!(picture(&f), start);
}

/// The step has put a reminder on an item outside the part before the draft. That goes along, and so does its item.
#[test]
fn the_reminders_of_the_step_are_always_held() {
    let f = large();
    let step = begin_step(&f);
    f.edit(&step, |e| reminder(e, "zu Dose", json!({"task_id": "Dose"}))).unwrap();
    let (draft, open) = begin(&f, &step, Scope::Folder("Schule".into()));
    assert_eq!(ids_by_name(&open.copy), ["zu Dose"]);
    // its item lies in another one
    assert_eq!(ids_in(&open, Table::Task).len(), 2);
    // it stands in the workspace as well, and the yes changes nothing about it
    assert_eq!(f.column(Table::Reminder, "zu Dose", "task_id"), "Dose");
    let diff = open.diff().unwrap();
    assert_eq!((diff.rows.len(), diff.done.len(), &diff.done[0].path[..]), (0, 1, &["Einkauf".into(), "Aldi".into(), "Milch".into(), "Dose".into()][..]));
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(f.column(Table::Reminder, "zu Dose", "state"), "open");
}

/// A reminder that is set at once may be about something the draft does not hold. Only the workspace has it then.
#[test]
fn a_reminder_set_at_once_may_lie_outside_the_part() {
    let f = large();
    let start = picture(&f);
    let step = begin_step(&f);
    let (draft, open) = begin(&f, &step, Scope::Folder("Schule".into()));
    f.edit_at_once(&step, |e| reminder(e, "draußen", json!({"task_id": "Dose"}))).unwrap();
    f.edit_at_once(&step, |e| reminder(e, "drin", json!({"note_id": "Brüche"}))).unwrap();
    f.edit_at_once(&step, |e| e.update(Table::Reminder, "draußen", row(json!({"title": "Dose!"})))).unwrap();
    assert_eq!(fault(open.read(|r| r.get(Table::Reminder, "draußen"))), DraftFault::Scope);
    assert_eq!(ids_by_name(&f), ["draußen", "drin"]);
    // both in one go cannot be: the draft would not know of the change to its own
    let both = f.edit_at_once(&step, |e| {
        e.update(Table::Reminder, "drin", row(json!({"title": "x"})))?;
        e.update(Table::Reminder, "draußen", row(json!({"title": "x"})))
    });
    assert_eq!(fault(both), DraftFault::Scope);
    let diff = f.open_draft(&draft.id).unwrap().diff().unwrap();
    assert_eq!((diff.rows.len(), diff.done.iter().map(|change| change.title.as_str()).collect::<BTreeSet<_>>()), (0, BTreeSet::from(["Dose!", "drin"])));
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    let column = |id, column| f.column(Table::Reminder, id, column);
    assert_eq!((column("draußen", "task_id"), column("draußen", "title"), column("drin", "note_id")), ("Dose".into(), "Dose!".into(), "Brüche".into()));
    f.undo(&step).unwrap();
    assert_eq!(picture(&f), start);
}

fn ids_by_name(ws: &Workspace) -> Vec<String> {
    ws.read(|r| r.rows("SELECT id FROM reminder ORDER BY id", [], |r| r.get(0))).unwrap()
}
