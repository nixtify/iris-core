//! Taking steps back: exact, whole, and refused by name when something has changed in between.

use super::*;

/// A small workspace with every table in use.
pub(super) fn filled() -> Fixture {
    let f = fixture();
    f.user(|e| {
        folder(e, "Schule", None)?;
        folder(e, "Mathe", Some("Schule"))?;
        note(e, "Brüche", Some("Mathe"))?;
        note(e, "Idee", None)?;
        list(e, "Einkauf")?;
        section(e, "Aldi", "Einkauf")?;
        e.insert(Table::Place, row(json!({"id": "p", "name": "Musterplatz", "lat": 52.1, "lon": 13.4})))?;
        e.insert(Table::Task, row(json!({"id": "Milch", "list_id": "Einkauf", "section_id": "Aldi", "place_id": "p", "title": "Milch",
            "quantity": 0.1 + 0.2, "unit": "l", "due_date": "2027-01-15", "due_time": "08:00", "due_zone": "Europe/Berlin"})))?;
        task(e, "Dose", "Einkauf", None, Some("Milch"))?;
        e.insert(Table::Tag, row(json!({"id": "eilig", "name": "eilig", "color": "red"})))?;
        e.insert(Table::NoteTag, row(json!({"note_id": "Idee", "tag_id": "eilig"})))?;
        e.insert(Table::TaskTag, row(json!({"task_id": "Milch", "tag_id": "eilig"})))
    });
    f.pass(1_000);
    f
}

type Change<'a> = &'a dyn Fn(&mut Edit) -> Result<()>;

#[test]
fn takes_back_inserting_changing_and_deleting() {
    let f = filled();
    let start = picture(&f);
    let everything: [Change; 5] = [
        &|e| {
            folder(e, "neu", Some("Schule"))?;
            note(e, "neue Notiz", Some("neu")).map(drop)
        },
        &|e| {
            set(e, Table::Note, "Idee", json!({"title": "Plan", "body": "- [ ] **fett**\n", "folder_id": "Mathe", "pinned": 1}))?;
            set(e, Table::Task, "Milch", json!({"quantity": 3, "completed_at": e.now(), "section_id": null, "priority": 3}))
        },
        &|e| {
            e.delete(Table::Note, "Brüche")?;
            e.delete(Table::Folder, "Mathe")?;
            e.delete(Table::Folder, "Schule")
        },
        &|e| {
            e.delete(Table::Task, "Dose")?;
            e.delete(Table::Task, "Milch")?;
            e.delete(Table::Section, "Aldi")?;
            e.delete(Table::List, "Einkauf")?;
            e.delete(Table::Place, "p")
        },
        // a row that comes and goes within the step, and one that changes more than once
        &|e| {
            note(e, "kurz", None)?;
            e.delete(Table::Note, "kurz")?;
            set(e, Table::Note, "Idee", json!({"title": "eins"}))?;
            set(e, Table::Note, "Idee", json!({"title": "zwei"}))?;
            e.reorder(Table::Note, "Idee", Slot::First)
        },
    ];
    for (n, change) in everything.into_iter().enumerate() {
        let (step, _) = f.agent(change);
        assert_ne!(picture(&f), start, "change {n}");
        let undone = f.undo(&step).unwrap().step;
        assert_eq!((undone.id, undone.state), (step, State::Undone));
        assert_eq!(picture(&f), start, "change {n}");
    }
    assert_sound(&f.raw());
}

#[test]
fn the_positions_are_the_old_ones_when_nothing_else_moved() {
    let f = filled();
    let position = |id| f.column(Table::Note, id, "position");
    let before = position("Idee");
    let (step, _) = f.agent(|e| set(e, Table::Note, "Idee", json!({"folder_id": "Mathe"})));
    f.undo(&step).unwrap();
    assert_eq!(position("Idee"), before);
}

#[test]
fn deleting_takes_the_tag_links_along_and_undo_brings_them_back() {
    let f = filled();
    let start = picture(&f);
    let (step, _) = f.agent(|e| e.delete(Table::Tag, "eilig"));
    assert!(!picture(&f).0.keys().any(|(t, _)| matches!(t, Table::Tag | Table::NoteTag | Table::TaskTag)));
    f.undo(&step).unwrap();
    assert_eq!(picture(&f), start);
}

/// Undoes `step` and checks that it is refused for `expected` and changes nothing.
pub(super) fn assert_refused(f: &Fixture, step: &str, expected: &[Problem]) {
    let before = picture(f);
    assert_eq!(refused(f.undo(step)), expected);
    assert_eq!(picture(f), before);
    assert_eq!(f.step(step).unwrap().state, State::Kept, "it can be tried again");
}

#[test]
fn a_row_changed_since_refuses_the_whole_step() {
    let f = filled();
    let (step, _) = f.agent(|e| {
        set(e, Table::Note, "Idee", json!({"title": "Plan"}))?;
        set(e, Table::Note, "Brüche", json!({"title": "Bruchrechnung"}))
    });
    f.user(|e| set(e, Table::Note, "Idee", json!({"title": "Plan C"})));
    let changed = |id: &str, name: &str| Problem { table: Table::Note, id: id.into(), name: name.into(), reason: Reason::Changed };
    assert_refused(&f, &step, &[changed("Idee", "Plan C")]);
    f.user(|e| {
        e.delete(Table::Note, "Idee")?;
        set(e, Table::Note, "Brüche", json!({"title": "anders"}))
    });
    // the deleted row goes by the name it had
    assert_refused(&f, &step, &[changed("Brüche", "anders"), changed("Idee", "Plan C")]);
}

/// An open step of the agent waits while the person works on in the same note. Only the agent's columns go back.
#[test]
fn a_change_between_two_writes_of_a_step_stays() {
    let f = filled();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"title": "Plan"}))).unwrap();
    let (by_hand, _) = f.try_step(Origin::User, |e| set(e, Table::Note, "Idee", json!({"body": "Milch, Brot, Käse"}))).unwrap();
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"pinned": 1}))).unwrap();
    f.end_step(&step).unwrap();
    f.undo(&step).unwrap();
    let now = ["title", "pinned", "body"].map(|c| f.column(Table::Note, "Idee", c));
    assert_eq!(now, [json!("Idee"), json!(0), json!("Milch, Brot, Käse")]);
    f.undo(&by_hand).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "body"), "Text von Idee", "the person's step goes back on its own");
}

/// What the person wrote is in no `after` of the step here, so only the way between the writes shows it.
#[test]
fn a_change_of_the_same_column_between_two_writes_refuses_the_step() {
    let f = filled();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"body": "vom Agenten"}))).unwrap();
    f.user(|e| set(e, Table::Note, "Idee", json!({"body": "von Hand getippt"})));
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"body": "von Hand getippt, ergänzt"}))).unwrap();
    f.end_step(&step).unwrap();
    assert_refused(&f, &step, &[problem(Table::Note, "Idee", Reason::Changed)]);
}

#[test]
fn a_new_note_the_person_wrote_in_is_not_taken_back() {
    let f = filled();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&step, |e| note(e, "neu", None)).unwrap();
    f.user(|e| set(e, Table::Note, "neu", json!({"body": "von Hand getippt"})));
    f.edit(&step, |e| set(e, Table::Note, "neu", json!({"title": "Plan B"}))).unwrap();
    f.end_step(&step).unwrap();
    assert_refused(&f, &step, &[Problem { name: "Plan B".into(), ..problem(Table::Note, "neu", Reason::Changed) }]);
}

/// Two open steps take turns on one note. `second` is what the other one writes in between.
fn interleaved(second: Value) -> (Fixture, [String; 2]) {
    let f = filled();
    let steps = [0, 1].map(|_| f.begin_step(Origin::Agent, None, "").unwrap());
    f.edit(&steps[0], |e| set(e, Table::Note, "Idee", json!({"title": "eins"}))).unwrap();
    f.edit(&steps[1], |e| set(e, Table::Note, "Idee", second)).unwrap();
    f.edit(&steps[0], |e| set(e, Table::Note, "Idee", json!({"title": "drei"}))).unwrap();
    steps.iter().for_each(|step| assert!(f.end_step(step).unwrap()));
    (f, steps)
}

#[test]
fn two_open_steps_on_one_row_do_not_overwrite_each_other() {
    for order in [[0, 1], [1, 0]] {
        let (f, steps) = interleaved(json!({"body": "von zwei"}));
        let texts = || ["title", "body"].map(|c| f.column(Table::Note, "Idee", c));
        f.undo(&steps[order[0]]).unwrap();
        assert_eq!(texts(), [["Idee", "von zwei"], ["drei", "Text von Idee"]][order[0]]);
        f.undo(&steps[order[1]]).unwrap();
        assert_eq!(texts(), ["Idee", "Text von Idee"]);
    }
}

#[test]
fn two_open_steps_on_one_column_are_both_refused() {
    let (f, steps) = interleaved(json!({"title": "zwei"}));
    for step in &steps {
        assert_refused(&f, step, &[Problem { name: "drei".into(), ..problem(Table::Note, "Idee", Reason::Changed) }]);
    }
}

/// Moving a row in between is no change of its content, and neither is a change that was taken back.
#[test]
fn what_leaves_the_content_alone_between_two_writes_is_no_change() {
    let f = filled();
    let start = picture(&f).0;
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"title": "Plan"}))).unwrap();
    f.user(|e| note(e, "davor", None).and(e.reorder(Table::Note, "davor", Slot::First)));
    let (changed, _) = f.agent(|e| set(e, Table::Note, "Idee", json!({"body": "kurz"})));
    f.undo(&changed).unwrap();
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"pinned": 1}))).unwrap();
    f.end_step(&step).unwrap();
    f.undo(&step).unwrap();
    f.user(|e| e.delete(Table::Note, "davor"));
    assert_eq!(picture(&f).0, start);
}

#[test]
fn position_and_modified_at_are_no_change() {
    let f = filled();
    let (step, _) = f.agent(|e| set(e, Table::Note, "Idee", json!({"title": "Plan"})));
    f.pass(1_000);
    f.user(|e| {
        note(e, "davor", None)?;
        e.reorder(Table::Note, "davor", Slot::First)?;
        e.reorder(Table::Note, "Idee", Slot::First)?;
        set(e, Table::Note, "Idee", json!({"title": "x"}))
    });
    f.user(|e| set(e, Table::Note, "Idee", json!({"title": "Plan"})));
    f.undo(&step).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "title"), "Idee");
    assert_eq!(picture(&f).1["note folder_id=null"], ["Idee", "davor"], "the user's order stays");
}

#[test]
fn later_steps_are_taken_back_first() {
    let f = filled();
    let start = picture(&f);
    let (first, _) = f.agent(|e| set(e, Table::Note, "Idee", json!({"title": "eins"})));
    let (second, _) = f.agent(|e| set(e, Table::Note, "Idee", json!({"title": "zwei"})));
    assert_eq!(refused(f.undo(&first)).len(), 1);
    f.undo(&second).unwrap();
    f.undo(&first).unwrap();
    assert_eq!(picture(&f), start);
}

// The five cases in which the rows are as the step left them, but the result would break a rule.

#[test]
fn refuses_when_something_new_lies_in_what_would_go() {
    let f = filled();
    let (step, _) = f.agent(|e| {
        folder(e, "neu", None)?;
        list(e, "neue Liste")
    });
    f.user(|e| note(e, "Zettel", Some("neu")));
    assert_refused(&f, &step, &[problem(Table::Folder, "neu", Reason::UsedBy { table: Table::Note, id: "Zettel".into() })]);
    f.user(|e| {
        e.delete(Table::Note, "Zettel")?;
        task(e, "Brot", "neue Liste", None, None)
    });
    assert_refused(&f, &step, &[problem(Table::List, "neue Liste", Reason::UsedBy { table: Table::Task, id: "Brot".into() })]);
}

#[test]
fn refuses_when_the_old_folder_is_gone() {
    let f = filled();
    let (step, _) = f.agent(|e| set(e, Table::Note, "Brüche", json!({"folder_id": null})));
    f.user(|e| e.delete(Table::Folder, "Mathe"));
    assert_refused(&f, &step, &[problem(Table::Note, "Brüche", Reason::Missing { column: "folder_id" })]);
}

#[test]
fn refuses_when_the_old_name_is_taken() {
    let f = filled();
    let (step, _) = f.agent(|e| set(e, Table::Folder, "Schule", json!({"name": "Uni"})));
    f.user(|e| e.insert(Table::Folder, row(json!({"id": "x", "name": "schule"}))));
    assert_refused(&f, &step, &[problem(Table::Folder, "Schule", Reason::NameTaken)]);
}

#[test]
fn refuses_when_folders_would_lie_in_each_other() {
    let f = filled();
    // Mathe leaves Schule, then Schule goes into Mathe
    let (step, _) = f.agent(|e| set(e, Table::Folder, "Mathe", json!({"parent_id": null})));
    f.user(|e| set(e, Table::Folder, "Schule", json!({"parent_id": "Mathe"})));
    assert_refused(&f, &step, &[problem(Table::Folder, "Mathe", Reason::Cycle)]);
}

#[test]
fn refuses_when_the_section_is_in_another_list_now() {
    let f = filled();
    let (step, _) = f.agent(|e| set(e, Table::Task, "Milch", json!({"section_id": null})));
    f.user(|e| {
        list(e, "Baumarkt")?;
        set(e, Table::Section, "Aldi", json!({"list_id": "Baumarkt"}))
    });
    assert_refused(&f, &step, &[problem(Table::Task, "Milch", Reason::OtherList { column: "section_id" })]);
}

/// The journal keeps numbers as JSON; one that comes back a bit off would look like a change by the person.
#[test]
fn quantities_survive_the_journal_to_the_last_bit() {
    let f = fixture();
    f.user(|e| list(e, "L"));
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let quantities: Vec<f64> = std::iter::repeat_with(|| {
        seed = seed.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        f64::from_bits((seed >> 12) | (1023 << 52)) * 1e-3
    })
    .take(2_000)
    .collect();
    let (step, _) = f.agent(|e| {
        quantities.iter().try_for_each(|q| e.insert(Table::Task, row(json!({"list_id": "L", "title": "x", "quantity": q}))).map(drop))
    });
    f.undo(&step).unwrap();
    assert!(ids(&f, Table::Task).is_empty());
}
