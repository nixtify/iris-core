//! What the person did while the preview waited: beside the draft it stays, and against it nothing lands and every row is
//! named.

use super::*;

/// Commits a draft with `draft` after the person has done `by_hand`, and returns the rows it is refused for.
fn refused(f: &Fixture, draft: impl FnOnce(&mut Edit) -> Result<()>, by_hand: impl FnOnce(&mut Edit) -> Result<()>) -> Vec<Problem> {
    let draft = previewed(f, draft);
    f.pass(1_000);
    f.user(by_hand);
    let before = picture(f);
    let DraftFault::Conflicts { rows, total } = fault(f.commit_draft(&draft.id, 1)) else { panic!("another fault") };
    assert_eq!(rows.len(), total.min(20));
    assert_eq!(picture(f), before, "nothing has landed");
    assert_eq!(f.draft().unwrap(), Some(draft.clone()), "the draft still waits");
    assert_eq!(f.step(&draft.step_id).unwrap().state, State::Open);
    assert_sound(&f.raw());
    rows
}

#[test]
fn a_folder_or_list_that_goes_must_not_take_something_new_along() {
    let f = filled();
    let rows = refused(
        &f,
        |e| e.delete(Table::Note, "Brüche").and(e.delete(Table::Folder, "Mathe")).and(e.delete(Table::Folder, "Schule")),
        |e| note(e, "neu", Some("Mathe")).map(drop),
    );
    // that the folder around it cannot go either only follows
    assert_eq!(rows, [problem(Table::Folder, "Mathe", Reason::UsedBy { table: Table::Note, id: "neu".into() })]);

    let f = filled();
    f.user(|e| list(e, "Baumarkt"));
    let rows = refused(&f, |e| e.delete(Table::List, "Baumarkt"), |e| task(e, "Dübel", "Baumarkt", None, None).map(drop));
    assert_eq!(rows, [problem(Table::List, "Baumarkt", Reason::UsedBy { table: Table::Task, id: "Dübel".into() })]);
}

#[test]
fn a_name_that_was_free_may_be_taken() {
    let f = filled();
    let rows = refused(
        &f,
        |e| set(e, Table::Folder, "Schule", json!({"name": "Uni"})),
        |e| e.insert(Table::Folder, row(json!({"id": "x", "name": "uni"}))).map(drop),
    );
    assert_eq!(rows, [Problem { name: "Uni".into(), ..problem(Table::Folder, "Schule", Reason::NameTaken) }]);
}

/// The draft makes a folder that the person makes too. What it puts in there is no conflict of its own.
#[test]
fn a_new_folder_with_a_taken_name_is_the_only_row_named() {
    let f = filled();
    let rows = refused(
        &f,
        |e| folder(e, "Uni", None).and(set(e, Table::Note, "Idee", json!({"folder_id": "Uni"}))).and(note(e, "neu", Some("Uni"))).map(drop),
        |e| e.insert(Table::Folder, row(json!({"id": "x", "name": "UNI"}))).map(drop),
    );
    assert_eq!(rows, [problem(Table::Folder, "Uni", Reason::NameTaken)]);
}

#[test]
fn folders_never_end_up_in_each_other() {
    let f = filled();
    f.user(|e| folder(e, "A", None).and(folder(e, "B", None)));
    let into = |folder: &'static str, parent: &'static str| move |e: &mut Edit| set(e, Table::Folder, folder, json!({"parent_id": parent}));
    assert_eq!(refused(&f, into("A", "B"), into("B", "A")), [problem(Table::Folder, "A", Reason::Cycle)]);
}

#[test]
fn a_section_stays_in_the_list_of_its_items() {
    let f = filled();
    f.user(|e| list(e, "Baumarkt").and(section(e, "Rewe", "Einkauf")));
    let rows = refused(
        &f,
        |e| set(e, Table::Task, "Milch", json!({"section_id": "Rewe"})),
        |e| set(e, Table::Section, "Rewe", json!({"list_id": "Baumarkt"})),
    );
    assert_eq!(rows, [problem(Table::Task, "Milch", Reason::OtherList { column: "section_id" })]);
}

#[test]
fn a_place_to_go_to_may_be_gone() {
    let f = filled();
    f.user(|e| folder(e, "leer", None));
    let rows = refused(&f, |e| set(e, Table::Note, "Idee", json!({"folder_id": "leer"})), |e| e.delete(Table::Folder, "leer"));
    assert_eq!(rows, [problem(Table::Note, "Idee", Reason::Missing { column: "folder_id" })]);
}

/// On its way the note was in that folder, but it does not stay there.
#[test]
fn a_folder_the_draft_only_passed_through_may_go() {
    let f = filled();
    f.user(|e| folder(e, "leer", None));
    let draft = begun(&f, |e| set(e, Table::Note, "Idee", json!({"folder_id": "leer"})));
    f.open_draft(&draft.id).unwrap().edit(|e| set(e, Table::Note, "Idee", json!({"folder_id": "Mathe"}))).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.user(|e| e.delete(Table::Folder, "leer"));
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "folder_id"), "Mathe");
}

/// What the draft changed there and back is none of its changes, so it does not matter what became of it.
#[test]
fn a_row_the_draft_left_as_it_was_may_go() {
    let f = filled();
    let draft = begun(&f, |e| set(e, Table::Note, "Idee", json!({"title": "Plan"})));
    f.open_draft(&draft.id).unwrap().edit(|e| set(e, Table::Note, "Idee", json!({"title": "Idee"}))).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.user(|e| e.delete(Table::Note, "Idee"));
    assert!(!f.commit_draft(&draft.id, 1).unwrap(), "nothing to undo");
    assert_no_trace(&f);
}

#[test]
fn what_the_person_changed_beside_the_draft_stays() {
    let f = filled();
    f.user(|e| note(e, "a", None).and(note(e, "b", None)));
    let draft = previewed(&f, |e| {
        set(e, Table::Note, "Idee", json!({"title": "Plan"}))?;
        e.reorder(Table::Note, "a", Slot::Last)
    });
    f.user(|e| {
        set(e, Table::Note, "Idee", json!({"body": "von Hand getippt"}))?;
        set(e, Table::Note, "Brüche", json!({"title": "Bruchrechnung"}))?;
        // only their order: no conflict
        e.reorder(Table::Note, "a", Slot::First)?;
        e.reorder(Table::Note, "Idee", Slot::Last)
    });
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(["title", "body"].map(|c| f.column(Table::Note, "Idee", c)), ["Plan", "von Hand getippt"]);
    assert_eq!(f.column(Table::Note, "Brüche", "title"), "Bruchrechnung");
    assert_eq!(picture(&f).1["note folder_id=null"], ["b", "a", "Idee"], "a goes behind b, as in the draft");
    f.undo(&draft.step_id).unwrap();
    assert_eq!(["title", "body"].map(|c| f.column(Table::Note, "Idee", c)), ["Idee", "von Hand getippt"]);
}

#[test]
fn a_column_both_have_changed_refuses_the_draft() {
    let f = filled();
    let title = |title: &'static str| move |e: &mut Edit| set(e, Table::Note, "Idee", json!({"title": title}));
    assert_eq!(refused(&f, title("Plan"), title("Plan C")), [Problem { name: "Plan C".into(), ..problem(Table::Note, "Idee", Reason::Changed) }]);
    // and a row that is gone goes by the name it had
    let f = filled();
    assert_eq!(refused(&f, title("Plan"), |e| e.delete(Table::Note, "Idee")), [problem(Table::Note, "Idee", Reason::Changed)]);
}

/// The order alone is no conflict, but a row that is gone has no place: refused as in an undo.
#[test]
fn a_row_the_draft_only_moved_must_still_be_there() {
    let f = filled();
    f.user(|e| folder(e, "leer", None));
    let rows = refused(&f, |e| e.reorder(Table::Folder, "leer", Slot::First), |e| e.delete(Table::Folder, "leer"));
    assert_eq!(rows, [problem(Table::Folder, "leer", Reason::Changed)]);
}

/// What the person has deleted themselves is as the draft wants it. The rest lands, and undo takes back only that.
#[test]
fn what_both_delete_is_no_conflict() {
    let f = filled();
    let draft = previewed(&f, |e| e.delete(Table::Task, "Dose").and(e.delete(Table::Task, "Milch")).and(e.delete(Table::Note, "Brüche")));
    f.pass(1_000);
    f.user(|e| e.delete(Table::Task, "Dose").and(e.delete(Table::Note, "Brüche")));
    assert!(f.commit_draft(&draft.id, 1).unwrap(), "Milch is left to undo");
    assert_sound(&f.raw());
    f.undo(&draft.step_id).unwrap();
    let there = |table, id| f.read(|r| r.get(table, id)).unwrap().is_some();
    assert_eq!([there(Table::Task, "Milch"), there(Table::Task, "Dose"), there(Table::Note, "Brüche")], [true, false, false]);

    // with all of it gone the yes has nothing left to do, but "undo" is still about it and not about the request before
    let f = filled();
    let before = f.begin_step(Origin::Agent, None, "").unwrap();
    f.try_edit(&before, |e| Ok(note(e, "vorher", None).map(drop)?)).unwrap();
    f.end_step(&before).unwrap();
    let draft = previewed(&f, |e| e.delete(Table::Note, "Idee"));
    f.user(|e| e.delete(Table::Note, "Idee"));
    assert!(f.commit_draft(&draft.id, 1).unwrap());
    let latest = f.latest_step(Origin::Agent, 0, None).unwrap().unwrap();
    assert_eq!(latest.id, draft.step_id);
    assert!(f.undo(&latest.id).unwrap().changes.is_empty());
    assert!(f.read(|r| r.get(Table::Note, "vorher")).unwrap().is_some());
}

/// The person has not seen their new text in the preview that deletes the note.
#[test]
fn a_note_that_goes_must_be_as_the_draft_found_it() {
    let f = filled();
    let rows = refused(&f, |e| e.delete(Table::Note, "Brüche"), |e| set(e, Table::Note, "Brüche", json!({"body": "von Hand getippt"})));
    assert_eq!(rows, [problem(Table::Note, "Brüche", Reason::Changed)]);
    // also when the draft had changed another column of it before
    let f = filled();
    let rows = refused(
        &f,
        |e| set(e, Table::Note, "Brüche", json!({"title": "x"})).and(e.delete(Table::Note, "Brüche")),
        |e| set(e, Table::Note, "Brüche", json!({"pinned": 1})),
    );
    assert_eq!(rows, [problem(Table::Note, "Brüche", Reason::Changed)]);
}

#[test]
fn values_that_break_a_rule_together_are_told_by_row() {
    let f = filled();
    let rows = refused(
        &f,
        |e| set(e, Table::Task, "Dose", json!({"due_date": "2027-02-01", "due_time": "10:00", "due_zone": "Europe/Berlin"})).and(set(e, Table::Task, "Milch", json!({"due_date": null, "due_time": null, "due_zone": null}))),
        |e| set(e, Table::Task, "Milch", json!({"due_time": "09:00"})),
    );
    assert_eq!(rows, [problem(Table::Task, "Milch", Reason::Changed)]);
    let f = filled();
    f.user(|e| set(e, Table::Task, "Dose", json!({"due_date": "2027-02-01"})));
    let rows = refused(
        &f,
        |e| set(e, Table::Task, "Dose", json!({"due_date": null})),
        |e| set(e, Table::Task, "Dose", json!({"due_time": "10:00", "due_zone": "Europe/Berlin"})),
    );
    assert_eq!(rows, [problem(Table::Task, "Dose", Reason::Breaks { rule: "task_due_time".into() })]);
}

/// Unlike an undo, a commit does not leave a deleted tag out: the person has said yes to a note that has it.
#[test]
fn a_tag_that_is_gone_refuses_only_what_needs_it() {
    let f = filled();
    f.user(|e| e.insert(Table::Tag, row(json!({"id": "neu", "name": "neu"}))));
    let rows = refused(
        &f,
        |e| e.insert(Table::NoteTag, row(json!({"note_id": "Brüche", "tag_id": "neu"}))).map(drop),
        |e| e.delete(Table::Tag, "neu"),
    );
    assert_eq!(rows, [problem(Table::Note, "Brüche", Reason::Missing { column: "tag_id" })], "a link goes by its note");
    let f = filled();
    let rows = refused(&f, |e| set(e, Table::Tag, "eilig", json!({"color": "blue"})), |e| e.delete(Table::Tag, "eilig"));
    assert_eq!(rows, [Problem { name: "Eilig".into(), ..problem(Table::Tag, "eilig", Reason::Changed) }]);

    // the note goes, and its link with it: that the link has gone before does not matter
    for change in [&(|e: &mut Edit| e.delete(Table::Note, "Idee")) as &dyn Fn(&mut Edit) -> Result<()>, &|e| e.delete(Table::Tag, "eilig")] {
        let f = filled();
        let draft = previewed(&f, change);
        f.user(|e| e.delete(Table::Tag, "eilig"));
        f.commit_draft(&draft.id, 1).unwrap();
        assert_no_trace(&f);
    }
}

#[test]
fn every_row_in_the_way_is_named_at_once() {
    let f = filled();
    f.user(|e| folder(e, "leer", None).and(note(e, "a", None)));
    let mut rows = refused(
        &f,
        |e| {
            set(e, Table::Note, "a", json!({"folder_id": "leer"}))?;
            set(e, Table::Note, "Idee", json!({"title": "Plan"}))?;
            set(e, Table::Folder, "Schule", json!({"name": "Uni"}))?;
            set(e, Table::Task, "Milch", json!({"title": "Hafermilch"})).and(set(e, Table::Task, "Dose", json!({"priority": 1})))
        },
        |e| {
            e.delete(Table::Folder, "leer")?;
            set(e, Table::Note, "Idee", json!({"title": "Plan C"}))?;
            e.insert(Table::Folder, row(json!({"id": "x", "name": "Uni"})))?;
            set(e, Table::Task, "Dose", json!({"remark": "groß"}))
        },
    );
    rows.sort_by_key(|p| p.id.clone());
    let codes: Vec<(&str, &str, &str)> = rows.iter().map(|p| (p.id.as_str(), p.name.as_str(), p.reason.code())).collect();
    assert_eq!(codes, [("Idee", "Plan C", "changed"), ("Schule", "Uni", "name_taken"), ("a", "a", "missing")]);
}

/// The person has deleted the rows so long ago that the journal of it is gone. The draft still knows their names.
#[test]
fn a_row_nobody_remembers_is_named_all_the_same() {
    let f = filled();
    f.user(|e| ["a", "b", "c"].into_iter().try_for_each(|id| note(e, id, None).map(drop)));
    let draft = previewed(&f, |e| {
        set(e, Table::Note, "a", json!({"pinned": 1}))?;
        e.reorder(Table::Note, "b", Slot::First)?;
        e.delete(Table::Note, "c")
    });
    f.user(|e| ["a", "b", "c"].into_iter().try_for_each(|id| e.delete(Table::Note, id)));
    f.pass(60 * 24 * 60 * 60 * 1000);
    (0..110).for_each(|n| drop(f.user(|e| note(e, &format!("n{n}"), None))));
    let DraftFault::Conflicts { rows, .. } = fault(f.commit_draft(&draft.id, 1)) else { panic!("another fault") };
    // "c" is gone as the draft wants it
    assert_eq!(rows, ["a", "b"].map(|id| problem(Table::Note, id, Reason::Changed)));
}

#[test]
fn many_conflicts_are_counted_and_twenty_named() {
    let f = fixture();
    let all = |e: &mut Edit, title: &str| (0..30).try_for_each(|n| set(e, Table::Note, &format!("n{n}"), json!({"title": title})));
    f.user(|e| (0..30).try_for_each(|n| note(e, &format!("n{n}"), None).map(drop)));
    let draft = previewed(&f, |e| all(e, "Entwurf"));
    f.user(|e| all(e, "Hand"));
    let DraftFault::Conflicts { rows, total } = fault(f.commit_draft(&draft.id, 1)) else { panic!("another fault") };
    assert_eq!((rows.len(), total), (20, 30));
}

/// After a refusal the person can undo what was in the way, and the same yes works.
#[test]
fn a_refused_draft_can_be_committed_once_the_way_is_free() {
    let f = filled();
    let draft = previewed(&f, rebuild);
    let (step, _) = f.try_step(Origin::User, |e| note(e, "neu", Some("Mathe"))).unwrap();
    assert!(matches!(fault(f.commit_draft(&draft.id, 1)), DraftFault::Conflicts { total: 1, .. }));
    f.undo(&step).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_no_trace(&f);
}

/// The person has changed a row of the step in the moment before the draft began.
#[test]
fn no_draft_begins_over_a_change_of_the_person() {
    let f = filled();
    let step = begin_step(&f);
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"title": "Plan"})).and(set(e, Table::Note, "Brüche", json!({"title": "x"})))).unwrap();
    f.user(|e| set(e, Table::Note, "Idee", json!({"title": "Plan C"})));
    let before = picture(&f);
    let changed = Problem { name: "Plan C".into(), ..problem(Table::Note, "Idee", Reason::Changed) };
    assert_eq!(fault(f.begin_draft(&step, None)), DraftFault::Failed(vec![changed]));
    assert_eq!(picture(&f), before);
    assert_no_trace(&f);
    f.user(|e| set(e, Table::Note, "Idee", json!({"title": "Plan"})));
    assert!(f.end_step(&step).unwrap(), "what the step did is still a step");
    f.undo(&step).unwrap();
    assert_eq!(f.column(Table::Note, "Brüche", "title"), "Brüche");
}

/// Runs `change` after the copy is made and before the step's changes are taken back, then checks that there is no draft
/// and that nothing else has happened.
fn between(change: impl Fn(&Workspace, &str) + Send + Sync + 'static) -> DraftFault {
    let f = filled();
    let step = begin_step(&f);
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"title": "Plan"}))).unwrap();
    let other = open(&f.dir, &f.now);
    let (of, now) = (step.clone(), f.now.clone());
    // the copy is whole when the time is asked for
    let ws = open(&f.dir, &f.now).with_clock(move || {
        change(&other, &of);
        now.load(Ordering::Relaxed)
    });
    let fault = fault(ws.begin_draft(&step, None));
    assert_no_trace(&f);
    assert_ne!(f.column(Table::Note, "Idee", "title"), "Idee", "the step's change is still there");
    assert!(f.end_step(&step).unwrap());
    fault
}

#[test]
fn no_draft_begins_over_a_change_made_during_the_copy() {
    let by_hand = between(|ws, _| {
        let step = ws.begin_step(Origin::User, None, "").unwrap();
        ws.edit(&step, |e| set(e, Table::Note, "Idee", json!({"title": "Plan C"}))).unwrap();
        ws.end_step(&step).unwrap();
    });
    let changed = Problem { name: "Plan C".into(), ..problem(Table::Note, "Idee", Reason::Changed) };
    assert_eq!(by_hand, DraftFault::Failed(vec![changed]));
    // the copy would lack it, and the commit lose it
    let by_the_step = between(|ws, step| ws.edit(step, |e| set(e, Table::Note, "Brüche", json!({"title": "x"}))).unwrap());
    assert_eq!(by_the_step, DraftFault::State);
}
