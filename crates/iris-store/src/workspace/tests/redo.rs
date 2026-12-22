//! Undo is a step itself: it can be taken back, again and again, and says what it could not bring back.

use super::undo::{assert_refused, filled};
use super::*;

/// A step that adds, changes, moves and deletes.
fn mixed(f: &Fixture) -> String {
    f.agent(|e| {
        folder(e, "neu", Some("Schule"))?;
        set(e, Table::Note, "Brüche", json!({"folder_id": "neu", "title": "Bruchrechnung"}))?;
        e.delete(Table::Folder, "Mathe")?;
        e.delete(Table::Tag, "eilig")?;
        note(e, "vorn", None)?;
        e.reorder(Table::Note, "vorn", Slot::First)?;
        set(e, Table::Task, "Milch", json!({"section_id": null, "quantity": 2}))
    })
    .0
}

#[test]
fn undo_and_redo_alternate_through_any_step_of_the_chain() {
    let f = filled();
    let without = picture(&f);
    let step = mixed(&f);
    let with = picture(&f);
    let state = |id: &str| f.step(id).unwrap().state;

    let undo = f.undo(&step).unwrap().by;
    assert_eq!(picture(&f), without);
    let done = f.step(&undo).unwrap();
    assert_eq!((done.undoes.as_deref(), done.origin, done.state), (Some(step.as_str()), Origin::Agent, State::Kept));

    let redo = f.undo(&undo).unwrap().by;
    assert_eq!(picture(&f), with);
    assert_eq!([&step, &undo, &redo].map(|id| state(id)), [State::Kept, State::Undone, State::Kept]);

    // the step and its redo stand for the same change; either takes it back, and then both are undone
    let again = f.undo(&step).unwrap().by;
    assert_eq!(picture(&f), without);
    assert_eq!([&step, &undo, &redo, &again].map(|id| state(id)), [State::Undone, State::Kept, State::Undone, State::Kept]);
    assert!(matches!(f.undo(&redo), Err(Error::Undone(_))));

    let redo = f.undo(&undo).unwrap().by;
    assert_eq!(picture(&f), with);
    f.undo(&redo).unwrap();
    assert_eq!(picture(&f), without);
    assert_eq!([&step, &undo, &redo, &again].map(|id| state(id)), [State::Undone, State::Kept, State::Undone, State::Kept]);
    assert_sound(&f.raw());
}

#[test]
fn a_redo_does_not_overwrite_either() {
    let f = filled();
    let (step, _) = f.agent(|e| {
        e.delete(Table::Note, "Idee")?;
        set(e, Table::Note, "Brüche", json!({"title": "Bruchrechnung"}))
    });
    let undo = f.undo(&step).unwrap().by;
    // the note is back, and the person goes on writing in it
    f.user(|e| set(e, Table::Note, "Idee", json!({"body": "weitergeschrieben"})));
    f.user(|e| set(e, Table::Note, "Brüche", json!({"body": "auch hier"})));
    assert_refused(&f, &undo, &[problem(Table::Note, "Idee", Reason::Changed)]);
    f.user(|e| set(e, Table::Note, "Idee", json!({"body": "Text von Idee"})));
    f.undo(&undo).unwrap();
    assert_eq!(["title", "body"].map(|c| f.column(Table::Note, "Brüche", c)), ["Bruchrechnung", "auch hier"]);
}

#[test]
fn a_refused_undo_leaves_no_step() {
    let f = filled();
    let (step, _) = f.agent(|e| set(e, Table::Folder, "Schule", json!({"name": "Uni"})));
    f.user(|e| e.insert(Table::Folder, row(json!({"id": "x", "name": "schule"}))));
    let steps = || f.raw().query_row("SELECT count(*) FROM step", [], |r| r.get::<_, i64>(0)).unwrap();
    let before = steps();
    assert_refused(&f, &step, &[problem(Table::Folder, "Schule", Reason::NameTaken)]);
    assert_eq!(steps(), before);
}

/// A timer must not be stopped twice: the person may have set a new one in the meantime.
#[test]
fn effects_outside_are_handed_out_once_and_named_by_the_redo() {
    let f = fixture();
    let effects = json!({"tokens": ["volume:7"]});
    let step = f.begin_step(Origin::Agent, None, "Timer").unwrap();
    f.edit(&step, |e| note(e, "a", None)).unwrap();
    f.set_effects(&step, &effects).unwrap();
    f.end_step(&step).unwrap();

    let undone = f.undo(&step).unwrap();
    assert_eq!((undone.step.undoes, undone.step.effects), (None, effects.clone()));
    let redo = || {
        let redone = f.undo(&undone.by).unwrap();
        assert_eq!((redone.step.undoes.as_deref(), &redone.step.effects), (Some(step.as_str()), &effects), "what it does not bring back");
    };
    redo();
    let again = f.undo(&step).unwrap();
    assert_eq!((again.step.undoes, again.step.effects), (None, Value::Null));
    redo();
    assert_eq!(f.step(&again.by).unwrap().label, "Timer");
}

#[test]
fn an_import_is_never_taken_back() {
    let f = fixture();
    let (step, _) = f.try_step(Origin::Import, |e| note(e, "alt", None)).unwrap();
    assert!(matches!(f.undo(&step), Err(Error::Imported(id)) if id == step));
    assert_eq!(f.step(&step).unwrap().state, State::Kept);
    assert_eq!(ids(&f, Table::Note), ["alt"]);
}

/// The step goes first when old ones are dropped. Its undo still is one, and still can be taken back.
#[test]
fn an_undo_outlives_the_step_it_took_back() {
    let f = filled();
    let (step, _) = f.agent(|e| set(e, Table::Note, "Idee", json!({"title": "Plan"})));
    f.pass(31 * 24 * 60 * 60 * 1000);
    let undo = f.undo(&step).unwrap().by;
    for n in 0..99 {
        f.user(|e| note(e, &format!("n{n}"), None));
    }
    assert!(matches!(f.step(&step), Err(Error::NoStep(_))));
    assert_eq!(f.latest_step(Origin::Agent, 0, None).unwrap(), None);
    f.undo(&undo).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "title"), "Plan");
}
