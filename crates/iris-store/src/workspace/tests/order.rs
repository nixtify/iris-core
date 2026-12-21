//! The manual order.

use super::*;

/// Three notes in one folder, `a b c`.
fn abc() -> Fixture {
    let f = fixture();
    f.user(|e| ["a", "b", "c"].iter().try_for_each(|id| note(e, id, None).map(drop)));
    f
}

#[test]
fn new_rows_go_last_and_moves_write_one_row() {
    let f = abc();
    assert_eq!(ids(&f, Table::Note), ["a", "b", "c"]);
    let (step, _) = f.agent(|e| e.reorder(Table::Note, "c", Slot::After("a")));
    assert_eq!(ids(&f, Table::Note), ["a", "c", "b"]);
    let written: i64 = f.raw().query_row("SELECT count(*) FROM journal WHERE step_id = ?1", [&step], |r| r.get(0)).unwrap();
    assert_eq!(written, 1);
    f.agent(|e| e.reorder(Table::Note, "b", Slot::First));
    f.agent(|e| e.reorder(Table::Note, "a", Slot::Last));
    assert_eq!(ids(&f, Table::Note), ["b", "c", "a"]);
}

#[test]
fn a_move_that_changes_nothing_is_no_step() {
    let f = abc();
    for (id, slot) in [("a", Slot::First), ("b", Slot::After("a")), ("c", Slot::Last), ("b", Slot::After("b"))] {
        let step = f.begin_step(Origin::User, None, "").unwrap();
        f.edit(&step, |e| e.reorder(Table::Note, id, slot)).unwrap();
        assert!(!f.end_step(&step).unwrap(), "{id} {slot:?}");
    }
}

#[test]
fn a_move_is_no_change_of_content() {
    let f = abc();
    f.pass(1_000);
    f.agent(|e| e.reorder(Table::Note, "c", Slot::First));
    assert_eq!(f.column(Table::Note, "c", "modified_at"), START);
    f.agent(|e| set(e, Table::Note, "c", json!({"pinned": true})));
    assert_eq!(f.column(Table::Note, "c", "modified_at"), START + 1_000);
    assert_eq!(f.column(Table::Note, "c", "created_at"), START);
}

#[test]
fn moving_to_one_place_200_times_keeps_the_order() {
    let f = fixture();
    let mut expected: Vec<String> = (0..12).map(|n| format!("{n:02}")).collect();
    f.user(|e| expected.iter().try_for_each(|id| note(e, id, None).map(drop)));
    let mut steps = Vec::new();
    for _ in 0..200 {
        // always the last one, right behind the first
        let id = expected.pop().unwrap();
        let first = expected[0].clone();
        steps.push(f.agent(|e| e.reorder(Table::Note, &id, Slot::After(&first))).0);
        expected.insert(1, id);
        assert_eq!(ids(&f, Table::Note), expected);
    }
    let raw = f.raw();
    let renumbered: i64 = raw.query_row("SELECT count(DISTINCT step_id) FROM journal WHERE table_name = 'note' AND moved = 0", [], |r| r.get(0)).unwrap();
    assert!((1..=40).contains(&renumbered), "{renumbered} of 200 moves renumbered");
    // the last 100 steps are within reach, and going back passes several renumberings
    for step in steps.iter().rev().take(99) {
        f.undo(step).unwrap();
        let id = expected.remove(1);
        expected.push(id);
        assert_eq!(ids(&f, Table::Note), expected);
    }
}

#[test]
fn a_row_that_changes_its_folder_goes_last_there() {
    let f = abc();
    f.user(|e| {
        folder(e, "Schule", None)?;
        note(e, "x", Some("Schule"))
    });
    let (step, _) = f.agent(|e| set(e, Table::Note, "a", json!({"folder_id": "Schule"})));
    let order = |f: &Fixture| picture(f).1["note folder_id=\"Schule\""].clone();
    assert_eq!(order(&f), ["x", "a"]);
    f.undo(&step).unwrap();
    assert_eq!(order(&f), ["x"]);
    assert_eq!(picture(&f).1["note folder_id=null"], ["a", "b", "c"]);
}

#[test]
fn undo_puts_a_row_behind_its_old_neighbour() {
    let f = abc();
    // the neighbour has moved to the end in between
    let (step, _) = f.agent(|e| e.reorder(Table::Note, "b", Slot::First));
    f.user(|e| e.reorder(Table::Note, "a", Slot::Last));
    assert_eq!(ids(&f, Table::Note), ["b", "c", "a"]);
    f.undo(&step).unwrap();
    assert_eq!(ids(&f, Table::Note), ["c", "a", "b"]);
}

#[test]
fn undo_finds_the_place_after_renumbering_and_without_the_neighbour() {
    let f = abc();
    let (deleted, _) = f.agent(|e| e.delete(Table::Note, "b"));
    // squeeze new notes between a and c until the numbers are new
    f.user(|e| {
        for n in 0..15 {
            note(e, &format!("n{n:02}"), None)?;
            e.reorder(Table::Note, &format!("n{n:02}"), Slot::After("a"))?;
        }
        Ok(())
    });
    f.undo(&deleted).unwrap();
    assert_eq!(ids(&f, Table::Note)[..3], ["a", "b", "n14"]);

    let f = abc();
    let (deleted, _) = f.agent(|e| e.delete(Table::Note, "b"));
    f.user(|e| e.delete(Table::Note, "a"));
    f.undo(&deleted).unwrap();
    assert_eq!(ids(&f, Table::Note), ["b", "c"]);
}

#[test]
fn every_kind_of_sibling_has_its_own_order() {
    let f = fixture();
    f.agent(|e| {
        list(e, "L")?;
        section(e, "Aldi", "L")?;
        task(e, "oben", "L", None, None)?;
        task(e, "milch", "L", Some("Aldi"), None)?;
        task(e, "brot", "L", Some("Aldi"), None)?;
        // subtasks are siblings below their parent, whatever section they name
        task(e, "u1", "L", Some("Aldi"), Some("milch"))?;
        task(e, "u2", "L", None, Some("milch"))?;
        e.reorder(Table::Task, "brot", Slot::First)?;
        e.reorder(Table::Task, "u2", Slot::First)
    });
    let groups = picture(&f).1;
    assert_eq!(groups["task parent_id=null list_id=\"L\" section_id=\"Aldi\""], ["brot", "milch"]);
    assert_eq!(groups["task parent_id=null list_id=\"L\" section_id=null"], ["oben"]);
    assert_eq!(groups["task parent_id=\"milch\""], ["u2", "u1"]);
    let stranger = f.try_step(Origin::Agent, |e| e.reorder(Table::Task, "brot", Slot::After("oben")));
    assert!(matches!(stranger, Err(Error::NoRow { .. })), "no sibling: {stranger:?}");
    let unordered = f.try_step(Origin::Agent, |e| {
        let tag = e.insert(Table::Tag, row(json!({"name": "eilig"})))?;
        e.reorder(Table::Tag, &tag, Slot::First)
    });
    assert!(matches!(unordered, Err(Error::Column { table: Table::Tag, .. })), "{unordered:?}");
}

#[test]
fn the_end_of_the_numbers_renumbers() {
    let f = abc();
    f.raw().execute_batch(&format!("UPDATE note SET position = {} WHERE id = 'c'; UPDATE note SET position = {} WHERE id = 'a'", i64::MAX, i64::MIN)).unwrap();
    f.agent(|e| note(e, "d", None));
    f.agent(|e| e.reorder(Table::Note, "c", Slot::First));
    assert_eq!(ids(&f, Table::Note), ["c", "a", "b", "d"]);
}
