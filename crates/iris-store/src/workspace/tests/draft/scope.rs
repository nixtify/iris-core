//! A workspace too large to be copied: the draft holds one folder or one list, and says no to the rest.

use super::*;
use crate::{lists, notes};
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

#[test]
fn everything_outside_is_refused_and_not_shown_as_empty() {
    let f = large();
    let (_, open) = begin(&f, &begin_step(&f), Scope::Folder("Schule".into()));
    type Call<'a> = &'a dyn Fn(&mut Edit) -> Result<()>;
    let calls: [Call; 12] = [
        &|e| e.need(Table::Note, "alt").map(drop),
        &|e| e.get(Table::Task, "Milch").map(drop),
        &|e| set(e, Table::Note, "alt", json!({"title": "x"})),
        &|e| set(e, Table::Folder, "Archiv", json!({"name": "x"})),
        &|e| set(e, Table::List, "Einkauf", json!({"name": "x"})),
        &|e| e.reorder(Table::Folder, "Archiv", Slot::Last),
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
    // what is nowhere is still just that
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
