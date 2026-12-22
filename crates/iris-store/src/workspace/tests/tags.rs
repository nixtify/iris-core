//! A tag that is gone does not keep a note or an item from coming back. Only the link to it stays away, and undo says so.

use super::undo::{assert_refused, filled};
use super::*;

fn lost(table: Table, id: &str, name: &str) -> LostTag {
    LostTag { table, id: id.into(), name: name.into(), tag: "eilig".into() }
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
    assert_refused(&f, &step, &[problem(Table::Note, "Brüche", Reason::Missing { column: "folder_id" })]);
}
