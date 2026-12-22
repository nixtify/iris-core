//! What the journal keeps of a change, and that undo takes back exactly that beside the work of a second hand.

use super::undo::{assert_refused, filled};
use super::*;

/// The journal of a step: row, before, after, whether it moved.
fn journal(f: &Fixture, step: &str) -> Vec<(String, Value, Value, bool)> {
    let raw = f.raw();
    let mut stmt = raw.prepare("SELECT row_id, before, after, moved FROM journal WHERE step_id = ?1 ORDER BY seq").unwrap();
    let image = |json: Option<String>| json.map_or(Value::Null, |json| serde_json::from_str(&json).unwrap());
    let lines = stmt.query_map([step], |r| Ok((r.get(0)?, image(r.get(1)?), image(r.get(2)?), r.get(3)?))).unwrap();
    lines.map(|line| line.unwrap()).collect()
}

#[test]
fn a_change_costs_only_its_columns() {
    let f = filled();
    let whole = |id: &str| Value::Object(f.read(|r| r.need(Table::Note, id)).unwrap());
    let (step, _) = f.agent(|e| set(e, Table::Note, "Idee", json!({"title": "Plan", "body": "Text von Idee"})));
    let (before, after) = (json!({"title": "Idee", "modified_at": START}), json!({"title": "Plan", "modified_at": START + 1_000}));
    assert_eq!(journal(&f, &step), [("Idee".into(), before, after, false)]);

    // another place, although it has the same number: the note is the first one in both folders
    let (step, _) = f.agent(|e| set(e, Table::Note, "Idee", json!({"folder_id": "Schule"})));
    let (before, after) = (json!({"folder_id": null, "position": 1024}), json!({"folder_id": "Schule", "position": 1024}));
    assert_eq!(journal(&f, &step), [("Idee".into(), before, after, true)]);

    f.user(|e| set(e, Table::Note, "Idee", json!({"folder_id": "Mathe"})));
    let (step, _) = f.agent(|e| e.reorder(Table::Note, "Idee", Slot::First));
    assert_eq!(journal(&f, &step), [("Idee".into(), json!({"position": 2048}), json!({"position": 0}), true)]);

    let row = whole("Idee");
    let (step, _) = f.agent(|e| e.delete(Table::Note, "Idee"));
    assert_eq!(journal(&f, &step)[1], ("Idee".into(), row, Value::Null, true));
}

/// Three notes `a b c` and two that a step pushes behind `a` until everything has new numbers.
fn renumbered() -> (Fixture, String) {
    let f = fixture();
    f.user(|e| ["a", "b", "c", "x", "y"].iter().try_for_each(|id| note(e, id, None).map(drop)));
    let (step, _) = f.agent(|e| (0..14).try_for_each(|n| e.reorder(Table::Note, ["x", "y"][n % 2], Slot::After("a"))));
    assert!(journal(&f, &step).iter().any(|(id, _, _, moved)| id == "c" && !moved), "c got a new number");
    (f, step)
}

#[test]
fn a_neighbour_that_only_got_a_new_number_does_not_stand_in_the_way() {
    let (f, step) = renumbered();
    f.user(|e| {
        set(e, Table::Note, "c", json!({"body": "neu"}))?;
        e.delete(Table::Note, "b")
    });
    f.undo(&step).unwrap();
    assert_eq!(ids(&f, Table::Note), ["a", "c", "x", "y"]);
    assert_eq!(f.column(Table::Note, "c", "body"), "neu");
}

#[test]
fn a_place_means_nothing_in_the_folder_the_person_chose_since() {
    let f = filled();
    f.user(|e| ["a", "b", "c"].iter().try_for_each(|id| note(e, id, None).map(drop)));
    let (step, _) = f.agent(|e| {
        e.reorder(Table::Note, "c", Slot::First)?;
        set(e, Table::Note, "c", json!({"pinned": 1}))
    });
    f.user(|e| {
        set(e, Table::Note, "c", json!({"folder_id": "Mathe"}))?;
        note(e, "z", Some("Mathe")).map(drop)
    });
    let order = picture(&f).1;
    assert_eq!(order["note folder_id=\"Mathe\""], ["Brüche", "c", "z"]);
    f.undo(&step).unwrap();
    assert_eq!(picture(&f).1, order, "the person's order stays in both folders");
    assert_eq!(f.column(Table::Note, "c", "pinned"), 0);
}

#[test]
fn a_row_that_finds_neither_its_old_nor_its_present_siblings_goes_last() {
    let f = filled();
    f.user(|e| section(e, "Rewe", "Einkauf").and(task(e, "Brot", "Einkauf", Some("Rewe"), None)));
    let (step, _) = f.agent(|e| set(e, Table::Task, "Milch", json!({"parent_id": "Brot"})));
    // among subtasks the section says nothing about the place, among the others it does
    f.user(|e| set(e, Table::Task, "Milch", json!({"section_id": "Rewe"})));
    f.undo(&step).unwrap();
    assert_eq!(picture(&f).1["task parent_id=null list_id=\"Einkauf\" section_id=\"Rewe\""], ["Brot", "Milch"]);
}

/// Among subtasks the section says nothing about the place, so the step did not move the task. Undo does.
#[test]
fn a_row_that_only_undo_puts_among_other_siblings_goes_last() {
    let f = filled();
    f.user(|e| {
        section(e, "Rewe", "Einkauf")?;
        task(e, "a", "Einkauf", None, None)?;
        task(e, "zuletzt", "Einkauf", None, None)
    });
    let (step, _) = f.agent(|e| set(e, Table::Task, "Dose", json!({"section_id": "Rewe"})));
    f.user(|e| set(e, Table::Task, "Dose", json!({"parent_id": null})));
    let position = |id| f.column(Table::Task, id, "position");
    let undo = f.undo(&step).unwrap().by;
    assert_eq!(picture(&f).1["task parent_id=null list_id=\"Einkauf\" section_id=null"], ["a", "zuletzt", "Dose"]);
    assert_eq!(position("Dose"), 3 * 1024);
    f.undo(&undo).unwrap();
    assert_eq!(picture(&f).1["task parent_id=null list_id=\"Einkauf\" section_id=\"Rewe\""], ["Dose"]);
}

#[test]
fn refuses_when_old_and_new_values_break_a_rule_together() {
    let f = filled();
    let (step, _) = f.agent(|e| set(e, Table::Task, "Dose", json!({"due_date": "2027-02-01"})));
    f.user(|e| set(e, Table::Task, "Dose", json!({"due_time": "10:00", "due_zone": "Europe/Berlin"})));
    assert_refused(&f, &step, &[problem(Table::Task, "Dose", Reason::Breaks { rule: "task_due_time".into() })]);
}

/// The step took the date away and gave another one. The way back must not pass the moment without a date.
#[test]
fn several_changes_of_a_row_go_back_at_once() {
    let f = filled();
    f.user(|e| set(e, Table::Task, "Dose", json!({"due_date": "2027-02-01"})));
    let (step, _) = f.agent(|e| {
        set(e, Table::Task, "Dose", json!({"due_date": null}))?;
        set(e, Table::Task, "Dose", json!({"due_date": "2027-02-02"}))
    });
    f.user(|e| set(e, Table::Task, "Dose", json!({"due_time": "10:00", "due_zone": "Europe/Berlin"})));
    let undo = f.undo(&step).unwrap().by;
    assert_eq!(f.column(Table::Task, "Dose", "due_date"), "2027-02-01");
    assert_eq!(f.column(Table::Task, "Dose", "due_time"), "10:00");
    assert_eq!(journal(&f, &undo).len(), 1);
}

/// A folder the step made and dropped again: the note's way through it has to be gone backwards.
#[test]
fn a_reference_goes_back_the_way_it_came() {
    let f = filled();
    let start = picture(&f);
    let (step, _) = f.agent(|e| {
        folder(e, "neu", None)?;
        set(e, Table::Note, "Brüche", json!({"folder_id": "neu", "title": "eins"}))?;
        e.delete(Table::Folder, "Mathe")?;
        folder(e, "Ziel", None)?;
        set(e, Table::Note, "Brüche", json!({"folder_id": "Ziel", "title": "zwei"}))?;
        e.delete(Table::Folder, "neu")
    });
    f.undo(&step).unwrap();
    assert_eq!(picture(&f), start);
}

#[test]
fn text_from_before_the_step_deleted_the_note_comes_back() {
    let f = filled();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"title": "Plan"}))).unwrap();
    f.user(|e| set(e, Table::Note, "Idee", json!({"body": "von Hand getippt"})));
    f.edit(&step, |e| e.delete(Table::Note, "Idee")).unwrap();
    f.undo(&step).unwrap();
    assert_eq!(["title", "body"].map(|c| f.column(Table::Note, "Idee", c)), ["Idee", "von Hand getippt"]);
}

/// Such a note cannot come back, because it was not there before the step. The person has to hear of it.
#[test]
fn text_in_a_note_that_came_and_went_with_the_step_refuses_it() {
    let f = filled();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&step, |e| note(e, "neu", None)).unwrap();
    f.user(|e| set(e, Table::Note, "neu", json!({"body": "von Hand getippt"})));
    f.edit(&step, |e| e.delete(Table::Note, "neu")).unwrap();
    f.end_step(&step).unwrap();
    assert_refused(&f, &step, &[problem(Table::Note, "neu", Reason::Changed)]);
}

/// After an undo a row is as old as the newest change that is still in it.
#[test]
fn modified_at_is_the_time_of_the_newest_change_that_stays() {
    let f = filled();
    f.user(|e| note(e, "danach", None));
    let modified = || f.column(Table::Note, "Idee", "modified_at");
    let write = |step: &str, changes: Value| {
        f.pass(1_000);
        f.edit(step, |e| set(e, Table::Note, "Idee", changes)).unwrap();
        modified()
    };
    let by_hand = f.begin_step(Origin::User, None, "").unwrap();
    let begin = || f.begin_step(Origin::Agent, None, "").unwrap();

    let step = begin();
    write(&step, json!({"title": "eins"}));
    write(&step, json!({"pinned": 1}));
    f.pass(1_000);
    let undo = f.undo(&step).unwrap().by;
    assert_eq!(modified(), START, "nobody else has written");
    f.undo(&undo).unwrap();
    assert_eq!(modified(), START + 3_000, "the redo brings its time back too");

    let step = begin();
    write(&step, json!({"title": "zwei"}));
    let between = write(&by_hand, json!({"body": "dazwischen"}));
    write(&step, json!({"pinned": 0}));
    f.edit(&step, |e| note(e, "davor", None).and(e.reorder(Table::Note, "Idee", Slot::Last))).unwrap();
    f.undo(&step).unwrap();
    assert_eq!(modified(), between);

    let step = begin();
    write(&step, json!({"title": "drei"}));
    f.edit(&step, |e| e.reorder(Table::Note, "danach", Slot::First).and(e.reorder(Table::Note, "Idee", Slot::First))).unwrap();
    let after = write(&by_hand, json!({"body": "danach"}));
    f.undo(&step).unwrap();
    assert_eq!(modified(), after);
}

/// The step that added the note is long gone, and with it the line that has the time of the note.
#[test]
fn modified_at_comes_back_without_the_step_that_set_it() {
    let f = filled();
    f.pass(31 * 24 * 60 * 60 * 1000);
    (0..100).for_each(|n| drop(f.user(|e| note(e, &format!("n{n}"), None))));
    let left: i64 = f.raw().query_row("SELECT count(*) FROM journal WHERE row_id = 'Idee'", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0);
    let steps = [json!({"title": "Plan"}), json!({"body": "neu"})].map(|changes| {
        f.pass(1_000);
        f.agent(|e| set(e, Table::Note, "Idee", changes)).0
    });
    // the older one first, so that the time before the newer one is that of a change that is gone
    steps.iter().for_each(|step| drop(f.undo(step).unwrap()));
    assert_eq!(f.column(Table::Note, "Idee", "modified_at"), START);
}

/// The time follows from the changes that stand, whatever the order in which the others went and came back.
#[test]
fn modified_at_does_not_keep_the_time_of_a_change_that_is_gone() {
    let f = filled();
    let steps = ["title", "body", "folder_id"].map(|column| {
        f.pass(1_000);
        f.agent(|e| set(e, Table::Note, "Idee", json!({column: "Mathe"}))).0
    });
    let times = [1, 2, 3].map(|n| START + 1_000 + n * 1_000);
    // every way to take the three back, and then to bring them back
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut stands = [true; 3];
        let check = |stands: [bool; 3]| {
            let newest = (0..3).rev().find(|n| stands[*n]).map_or(START, |n| times[n]);
            assert_eq!(f.column(Table::Note, "Idee", "modified_at"), newest, "{order:?} {stands:?}");
        };
        let undos = order.map(|n| {
            let undo = f.undo(&steps[n]).unwrap().by;
            stands[n] = false;
            check(stands);
            (n, undo)
        });
        for (n, undo) in undos {
            f.undo(&undo).unwrap();
            stands[n] = true;
            check(stands);
        }
    }
}
