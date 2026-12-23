//! A tag that is gone does not stand in the way of an undo. What had it comes back without it, and undo says so; what got
//! it from the step goes as if the tag were still there.

use super::undo::{assert_refused, filled};
use super::*;

fn lost(table: Table, id: &str, name: &str) -> LostTag {
    LostTag { table, id: id.into(), name: name.into(), tag: "Eilig".into() }
}

/// The links of the workspace: owner and tag.
fn links(f: &Fixture) -> Vec<String> {
    let rows = picture(f).0;
    rows.into_keys().filter(|(table, _)| matches!(table, Table::NoteTag | Table::TaskTag)).map(|(_, id)| id).collect()
}

#[test]
fn a_note_comes_back_without_the_tag_that_is_gone() {
    let f = filled();
    f.user(|e| {
        e.insert(Table::Tag, row(json!({"id": "schön", "name": "schön"})))?;
        e.insert(Table::NoteTag, row(json!({"note_id": "Idee", "tag_id": "schön"})))
    });
    let (step, _) = f.agent(|e| {
        set(e, Table::Note, "Idee", json!({"title": "Plan"}))?;
        e.delete(Table::Note, "Idee")
    });
    f.user(|e| e.delete(Table::Tag, "eilig"));
    let gone = picture(&f);

    let undone = f.undo(&step).unwrap();
    // the note goes by the title it has now, not by the one it was deleted with
    assert_eq!(undone.lost, [lost(Table::Note, "Idee", "Idee")]);
    assert_eq!(["title", "body"].map(|c| f.column(Table::Note, "Idee", c)), ["Idee", "Text von Idee"]);
    assert_eq!(links(&f), [link("Idee", "schön")]);
    assert!(f.read(|r| r.get(Table::Tag, "eilig")).unwrap().is_none(), "the tag does not come back on its own");
    let back = picture(&f);

    let redone = f.undo(&undone.by).unwrap();
    assert_eq!((picture(&f), redone.lost), (gone, vec![]));
    let again = f.undo(&step).unwrap();
    assert_eq!((picture(&f), again.lost), (back, undone.lost));
    assert_sound(&f.raw());
}

#[test]
fn an_item_comes_back_without_the_tag_that_is_gone() {
    let f = filled();
    let (step, _) = f.agent(|e| {
        e.delete(Table::Task, "Dose")?;
        e.delete(Table::Task, "Milch")
    });
    let gone = picture(&f);
    let (tag, _) = f.try_step(Origin::User, |e| e.delete(Table::Tag, "eilig")).unwrap();
    let undone = f.undo(&step).unwrap();
    assert_eq!(undone.lost, [lost(Table::Task, "Milch", "Milch")]);
    assert_eq!((f.column(Table::Task, "Milch", "unit"), f.column(Table::Task, "Dose", "parent_id")), (json!("l"), json!("Milch")));
    assert!(links(&f).is_empty());

    // with the tag back in its place nothing is missing any more
    f.undo(&undone.by).unwrap();
    f.undo(&tag).unwrap();
    assert_eq!(picture(&f), gone);
    assert_eq!(f.undo(&step).unwrap().lost, []);
    assert!(links(&f).contains(&link("Milch", "eilig")));
}

#[test]
fn a_tag_that_goes_with_the_step_comes_back_with_its_links() {
    let f = filled();
    let start = picture(&f);
    let (step, _) = f.agent(|e| {
        e.delete(Table::Note, "Idee")?;
        e.delete(Table::Tag, "eilig")
    });
    assert_eq!(f.undo(&step).unwrap().lost, []);
    assert_eq!(picture(&f), start);
}

#[test]
fn a_link_from_within_the_step_is_not_missed() {
    let f = filled();
    let (step, _) = f.agent(|e| {
        let id = e.insert(Table::NoteTag, row(json!({"note_id": "Brüche", "tag_id": "eilig"})))?;
        e.delete(Table::NoteTag, &id)?;
        set(e, Table::Note, "Brüche", json!({"title": "Bruchrechnung"}))
    });
    f.user(|e| e.delete(Table::Tag, "eilig"));
    assert_eq!(f.undo(&step).unwrap().lost, [], "the note did not have the tag before the step either");
    assert_eq!(f.column(Table::Note, "Brüche", "title"), "Brüche");
}

#[test]
fn a_note_that_goes_with_the_undo_misses_no_tag() {
    let f = filled();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&step, |e| note(e, "neu", None)).unwrap();
    f.user(|e| e.insert(Table::NoteTag, row(json!({"note_id": "neu", "tag_id": "eilig"}))));
    f.edit(&step, |e| e.delete(Table::NoteTag, &link("neu", "eilig"))).unwrap();
    f.user(|e| e.delete(Table::Tag, "eilig"));
    assert_eq!(f.undo(&step).unwrap().lost, []);
    assert!(f.read(|r| r.get(Table::Note, "neu")).unwrap().is_none());
}

#[test]
fn everything_else_that_is_missing_still_refuses_the_step() {
    let f = filled();
    // the note of the link is gone, whether the tag is there or not
    let (step, _) = f.agent(|e| e.delete(Table::NoteTag, &link("Idee", "eilig")));
    f.user(|e| e.delete(Table::Note, "Idee"));
    let missing = [Problem { name: String::new(), ..problem(Table::NoteTag, &link("Idee", "eilig"), Reason::Missing { column: "note_id" }) }];
    assert_refused(&f, &step, &missing);
    f.user(|e| e.delete(Table::Tag, "eilig"));
    let refused = refused(f.undo(&step));
    assert!(refused.contains(&missing[0]), "{refused:?}");

    // and so is the folder of a note that has also lost its tag
    let f = filled();
    f.user(|e| set(e, Table::Note, "Idee", json!({"folder_id": "Mathe"})));
    let (step, _) = f.agent(|e| e.delete(Table::Note, "Idee").and(e.delete(Table::Note, "Brüche")));
    f.user(|e| e.delete(Table::Tag, "eilig").and(e.delete(Table::Folder, "Mathe")));
    let both = ["Brüche", "Idee"].map(|id| problem(Table::Note, id, Reason::Missing { column: "folder_id" }));
    assert_refused(&f, &step, &both);
}

/// Adds a note, or an item, that has the tag "eilig".
fn tagged(e: &mut Edit, owner: Table) -> Result<()> {
    match owner {
        Table::Note => note(e, "neu", None)?,
        _ => task(e, "neu", "Einkauf", None, Some("Milch"))?,
    };
    put_on(e, owner, "neu", "eilig")
}

fn put_on(e: &mut Edit, owner: Table, id: &str, tag: &str) -> Result<()> {
    let (links, column) = if owner == Table::Note { (Table::NoteTag, "note_id") } else { (Table::TaskTag, "task_id") };
    e.insert(links, row(json!({column: id, "tag_id": tag}))).map(drop)
}

/// The workspace when nothing but the deletion of "eilig" has happened.
fn only_without_the_tag() -> Picture {
    let f = filled();
    f.user(|e| e.delete(Table::Tag, "eilig"));
    picture(&f)
}

#[test]
fn what_the_step_tagged_goes_although_the_tag_is_gone() {
    for owner in [Table::Note, Table::Task] {
        let f = filled();
        let (step, _) = f.agent(|e| tagged(e, owner));
        f.user(|e| e.delete(Table::Tag, "eilig"));
        let there = picture(&f);

        let undone = f.undo(&step).unwrap();
        assert_eq!((picture(&f), undone.lost), (only_without_the_tag(), vec![]), "{owner:?}");
        let redone = f.undo(&undone.by).unwrap();
        assert_eq!((picture(&f), redone.lost), (there, vec![]), "{owner:?}");
        f.undo(&step).unwrap();
        assert_eq!(picture(&f), only_without_the_tag(), "{owner:?}");
        assert_sound(&f.raw());
    }
}

#[test]
fn a_tag_that_is_gone_excuses_no_other_change() {
    let f = filled();
    let (step, _) = f.agent(|e| tagged(e, Table::Note));
    f.user(|e| set(e, Table::Note, "neu", json!({"body": "von mir"})).and(e.delete(Table::Tag, "eilig")));
    assert_refused(&f, &step, &[problem(Table::Note, "neu", Reason::Changed)]);

    // the person took the tag off, and it still exists
    let f = filled();
    let (step, _) = f.agent(|e| tagged(e, Table::Note));
    f.user(|e| e.delete(Table::NoteTag, &link("neu", "eilig")));
    assert_refused(&f, &step, &[Problem { name: String::new(), ..problem(Table::NoteTag, &link("neu", "eilig"), Reason::Changed) }]);
}

#[test]
fn a_tag_the_step_deleted_itself_is_not_gone_by_another_hand() {
    let f = filled();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&step, |e| set(e, Table::Tag, "eilig", json!({"name": "Dringend"})).and(e.delete(Table::NoteTag, &link("Idee", "eilig")))).unwrap();
    f.user(|e| set(e, Table::Tag, "eilig", json!({"name": "Wichtig"})));
    f.edit(&step, |e| e.delete(Table::Tag, "eilig")).unwrap();
    f.end_step(&step).unwrap();
    // the name from the person would go with the undo
    assert_refused(&f, &step, &[Problem { name: "Wichtig".into(), ..problem(Table::Tag, "eilig", Reason::Changed) }]);
}

#[test]
fn an_undo_goes_back_although_the_tag_it_brought_a_link_to_is_gone() {
    let f = filled();
    let (step, _) = f.agent(|e| e.delete(Table::Note, "Idee"));
    let undone = f.undo(&step).unwrap();
    f.user(|e| e.delete(Table::Tag, "eilig"));
    let there = picture(&f);

    let redone = f.undo(&undone.by).unwrap();
    assert_eq!(redone.lost, []);
    assert!(f.read(|r| r.get(Table::Note, "Idee")).unwrap().is_none());
    assert_eq!(f.undo(&step).unwrap().lost, [lost(Table::Note, "Idee", "Idee")]);
    assert_eq!(picture(&f), there);
}

#[test]
fn a_tag_from_the_step_itself_may_be_gone_too() {
    let f = filled();
    let start = picture(&f);
    let (step, _) = f.agent(|e| {
        note(e, "neu", None)?;
        e.insert(Table::Tag, row(json!({"id": "schön", "name": "Schön"})))?;
        put_on(e, Table::Note, "neu", "schön")?;
        set(e, Table::Tag, "schön", json!({"color": "blue"}))
    });
    f.user(|e| e.delete(Table::Tag, "schön"));
    let there = picture(&f);

    let undone = f.undo(&step).unwrap();
    assert_eq!((picture(&f), undone.lost), (start, vec![]));
    f.undo(&undone.by).unwrap();
    assert_eq!(picture(&f), there, "the note comes back, the tag does not");
}

#[test]
fn a_tag_the_person_deleted_never_comes_back_with_the_step() {
    // the step deletes note and tag, undo brings both back, and then the person deletes the tag
    let story = || {
        let f = filled();
        let (step, _) = f.agent(|e| e.delete(Table::Note, "Idee").and(e.delete(Table::Tag, "eilig")));
        let undone = f.undo(&step).unwrap();
        f.user(|e| e.delete(Table::Tag, "eilig"));
        let there = picture(&f);
        let redone = f.undo(&undone.by).unwrap();
        assert!(f.read(|r| r.get(Table::Note, "Idee")).unwrap().is_none());
        (f, there, step, redone.by)
    };
    // the step and its redo can both be taken back next, with the same result
    let (f, there, step, _) = story();
    assert_eq!(f.undo(&step).unwrap().lost.len(), 3, "the tag, and that the note and the item had it");
    assert_eq!(picture(&f), there);
    let (f, there, _, redo) = story();
    f.undo(&redo).unwrap();
    assert_eq!(picture(&f), there);
}

#[test]
fn a_tag_that_is_gone_does_not_hold_up_the_rest_of_the_step() {
    let f = filled();
    let (step, _) = f.agent(|e| {
        e.insert(Table::Tag, row(json!({"id": "schön", "name": "Schön"})))?;
        set(e, Table::Tag, "eilig", json!({"name": "Dringend"}))?;
        set(e, Table::Note, "Idee", json!({"title": "Plan"}))
    });
    f.user(|e| e.delete(Table::Tag, "schön").and(e.delete(Table::Tag, "eilig")));
    let there = picture(&f);

    let undone = f.undo(&step).unwrap();
    // the old name of the one is lost; the other did not exist before the step
    let renamed = LostTag { table: Table::Tag, id: "eilig".into(), name: "Dringend".into(), tag: "Dringend".into() };
    assert_eq!(undone.lost, [renamed]);
    assert_eq!(f.column(Table::Note, "Idee", "title"), "Idee");
    f.undo(&undone.by).unwrap();
    assert_eq!(picture(&f), there);
}

#[test]
fn a_tag_older_than_the_journal_comes_back_with_the_step_that_deleted_it() {
    let f = filled();
    f.pass(31 * 24 * 60 * 60 * 1000);
    for n in 0..100 {
        f.user(|e| set(e, Table::Note, "Brüche", json!({"title": format!("Titel {n}")})));
    }
    let known: i64 = f.raw().query_row("SELECT count(*) FROM journal WHERE table_name = 'tag'", [], |r| r.get(0)).unwrap();
    assert_eq!(known, 0, "the journal no longer tells who added the tag");
    let before = picture(&f);
    let (step, _) = f.agent(|e| e.delete(Table::Tag, "eilig"));
    assert_eq!(f.undo(&step).unwrap().lost, []);
    assert_eq!(picture(&f), before);
}

#[test]
fn a_tag_that_is_only_undone_is_not_deleted() {
    let f = filled();
    let (added, _) = f.agent(|e| {
        e.insert(Table::Tag, row(json!({"id": "schön", "name": "Schön"})))?;
        put_on(e, Table::Note, "Idee", "schön")
    });
    let (renamed, _) = f.agent(|e| {
        set(e, Table::Tag, "schön", json!({"name": "Hübsch"}))?;
        set(e, Table::Note, "Brüche", json!({"title": "Bruchrechnung"}))
    });
    let there = picture(&f);
    let undone = f.undo(&renamed).unwrap();
    let gone = f.undo(&added).unwrap();

    // the tag can still come back, so the new name has to wait for it
    assert_refused(&f, &undone.by, &[Problem { name: "Schön".into(), ..problem(Table::Tag, "schön", Reason::Changed) }]);
    f.undo(&gone.by).unwrap();
    f.undo(&undone.by).unwrap();
    assert_eq!(picture(&f), there);
}

#[test]
fn an_undo_that_could_only_pass_over_a_tag_is_refused() {
    let f = filled();
    let start = picture(&f);
    let (step, _) = f.agent(|e| set(e, Table::Tag, "eilig", json!({"name": "Dringend"})));
    let (deleted, _) = f.try_step(Origin::User, |e| e.delete(Table::Tag, "eilig")).unwrap();
    assert_refused(&f, &step, &[Problem { name: "Dringend".into(), ..problem(Table::Tag, "eilig", Reason::Changed) }]);
    // so the way to the old name stays open
    f.undo(&deleted).unwrap();
    f.undo(&step).unwrap();
    assert_eq!(picture(&f), start);
}
