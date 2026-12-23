//! A draft that ends without the person having decided: what its step had done before comes back.

use super::*;

/// "Write milk on the list and tidy up my notes": the milk is done when the draft begins.
fn with_bread(f: &Fixture) -> Draft {
    let step = begin_step(f);
    f.edit(&step, |e| task(e, "Brot", "Einkauf", Some("Aldi"), None)).unwrap();
    f.edit(&step, |e| set(e, Table::Note, "Idee", json!({"title": "Plan"}))).unwrap();
    f.pass(1_000);
    let draft = f.begin_draft(&step, None).unwrap();
    f.open_draft(&draft.id).unwrap().edit(rebuild).unwrap();
    draft
}

fn both() -> Vec<Named> {
    vec![Named { name: "Plan".into(), ..named(Table::Note, "Idee") }, named(Table::Task, "Brot")]
}

/// The bread is there once, the rest as if there had been no draft, and all of it one step that can be taken back.
fn assert_back(f: &Fixture, draft: &Draft, start: &Picture, before: &Picture) {
    assert_eq!(&picture(f), before);
    assert_no_trace(f);
    f.end_step(&draft.step_id).unwrap();
    f.undo(&draft.step_id).unwrap();
    assert_eq!(&picture(f), start);
}

/// A workspace, what it is before the step and before the draft, and the draft.
fn drafted() -> (Fixture, Picture, Picture, Draft) {
    let f = filled();
    let start = picture(&f);
    let other = filled();
    other.ws.edit(&begin_step(&other), |e| task(e, "Brot", "Einkauf", Some("Aldi"), None).and(set(e, Table::Note, "Idee", json!({"title": "Plan"})))).unwrap();
    let draft = with_bread(&f);
    assert_eq!(picture(&f), start);
    (f, start, picture(&other), draft)
}

#[test]
fn a_draft_the_model_gives_up_brings_the_earlier_changes_back() {
    let (f, start, before, draft) = drafted();
    assert_eq!(f.abort_draft(&draft.id).unwrap(), BroughtBack { back: both(), missing: vec![] });
    assert_eq!(f.draft_notices().unwrap(), [], "whoever called knows it");
    assert_eq!(f.step(&draft.step_id).unwrap().state, State::Open, "the step can go on");
    assert_eq!(fault(f.abort_draft(&draft.id)), DraftFault::Gone);
    assert_back(&f, &draft, &start, &before);
}

/// "Take that back" then means what came back, and not what was done while the draft was being built.
#[test]
fn what_came_back_is_the_latest_step() {
    let (f, _, _, draft) = drafted();
    f.agent(|e| note(e, "dazwischen", None));
    f.abort_draft(&draft.id).unwrap();
    assert_eq!(f.latest_step(Origin::Agent, 0, None).unwrap().map(|step| step.id), Some(draft.step_id));
}

#[test]
fn a_crash_while_building_brings_them_back_with_a_notice() {
    let (f, start, before, draft) = drafted();
    let f = f.restart();
    let notice = DraftNotice { why: Why::Interrupted, step_id: draft.step_id.clone(), changes: BroughtBack { back: both(), missing: vec![] } };
    assert_eq!(f.draft_notices().unwrap(), std::slice::from_ref(&notice));
    // it stays until it was shown, and nothing comes back twice
    let f = f.restart();
    assert_eq!(f.draft_notices().unwrap(), [notice]);
    assert_back(&f, &draft, &start, &before);
    f.forget_draft_notices(1).unwrap();
    assert_eq!(f.draft_notices().unwrap(), []);
}

#[test]
fn a_preview_whose_file_is_lost_or_damaged_brings_them_back() {
    for damage in [None, Some(&b"kein SQLite, aber lang genug, um wie eine Datei auszusehen"[..]), Some(&b""[..])] {
        let (f, start, before, draft) = drafted();
        f.freeze_draft(&draft.id).unwrap();
        let path = file(&f, &format!("{}.db", draft.id));
        match damage {
            None => std::fs::remove_file(path).unwrap(),
            Some(bytes) => std::fs::write(path, bytes).unwrap(),
        }
        assert_eq!(fault(f.commit_draft(&draft.id, 1)), DraftFault::Lost);
        assert_eq!(picture(&f), start);
        let f = f.restart();
        assert_eq!(f.draft_notices().unwrap().iter().map(|n| n.why).collect::<Vec<_>>(), [Why::Lost]);
        assert_back(&f, &draft, &start, &before);
    }
}

/// What the person did in between has nothing to do with the bread, or is in another column.
#[test]
fn changes_beside_them_do_not_stop_them() {
    let (f, _, _, draft) = drafted();
    f.user(|e| set(e, Table::Note, "Idee", json!({"body": "von Hand getippt"})).and(e.delete(Table::Task, "Dose")).and(e.delete(Table::Task, "Milch")));
    assert_eq!(f.abort_draft(&draft.id).unwrap().missing, []);
    assert_eq!(["title", "body"].map(|c| f.column(Table::Note, "Idee", c)), ["Plan", "von Hand getippt"]);
    assert_eq!(f.column(Table::Task, "Brot", "section_id"), "Aldi");
}

#[test]
fn a_row_the_person_has_changed_stays_and_the_rest_comes_back() {
    let (f, _, _, draft) = drafted();
    f.user(|e| set(e, Table::Note, "Idee", json!({"title": "von Hand"})));
    let changes = BroughtBack { back: vec![named(Table::Task, "Brot")], missing: vec![Named { name: "von Hand".into(), ..named(Table::Note, "Idee") }] };
    let f = f.restart();
    assert_eq!(f.draft_notices().unwrap()[0].changes, changes);
    assert_eq!(f.column(Table::Note, "Idee", "title"), "von Hand");
    assert_eq!(ids(&f, Table::Task).iter().filter(|id| *id == "Brot").count(), 1);
    // the step is now what came back
    f.undo(&draft.step_id).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "title"), "von Hand");
    assert!(!ids(&f, Table::Task).contains(&"Brot".into()));
}

/// A step that made a folder and put things into it, and a hand that has taken the name in the meantime.
#[test]
fn what_needs_a_row_that_cannot_come_back_stays_out_with_it() {
    let f = filled();
    let step = begin_step(&f);
    f.edit(&step, |e| {
        folder(e, "Uni", None)?;
        note(e, "Skript", Some("Uni"))?;
        set(e, Table::Folder, "Schule", json!({"name": "Alt"}))?;
        note(e, "frei", None).map(drop)
    })
    .unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    f.user(|e| e.insert(Table::Folder, row(json!({"id": "x", "name": "uni"}))));
    let changes = f.abort_draft(&draft.id).unwrap();
    assert_eq!(changes.missing, [named(Table::Folder, "Uni"), named(Table::Note, "Skript")]);
    assert_eq!(f.column(Table::Folder, "Schule", "name"), "Alt");
    assert_eq!(f.column(Table::Note, "frei", "title"), "frei");
    assert_no_trace(&f);
}

/// The step had given a tag a color, and the person has deleted it before the draft began.
#[test]
fn a_tag_the_person_has_deleted_does_not_come_back() {
    let f = filled();
    let step = begin_step(&f);
    f.edit(&step, |e| set(e, Table::Tag, "eilig", json!({"color": "blue"})).and(note(e, "frei", None).map(drop))).unwrap();
    let (by_hand, _) = f.try_step(Origin::User, |e| e.delete(Table::Tag, "eilig")).unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    // it is there again, by the same hand, and must stay
    f.undo(&by_hand).unwrap();
    assert_eq!(f.abort_draft(&draft.id).unwrap(), BroughtBack { back: vec![named(Table::Note, "frei")], missing: vec![] });
    assert_eq!(f.column(Table::Tag, "eilig", "id"), "eilig");
    assert_no_trace(&f);
}

/// The row that breaks the rule is one of the person's; the item it hangs on is the one that has to stay.
#[test]
fn an_item_with_a_new_subtask_stays_in_the_list_of_that() {
    let f = filled();
    f.user(|e| list(e, "Baumarkt"));
    let step = begin_step(&f);
    f.edit(&step, |e| {
        set(e, Table::Task, "Milch", json!({"list_id": "Baumarkt", "section_id": null}))?;
        set(e, Table::Task, "Dose", json!({"list_id": "Baumarkt"}))?;
        task(e, "Brot", "Einkauf", None, None).map(drop)
    })
    .unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    f.user(|e| task(e, "neu", "Einkauf", None, Some("Milch")));
    let changes = f.abort_draft(&draft.id).unwrap();
    assert_eq!((changes.back, changes.missing), (vec![named(Table::Task, "Brot")], vec![named(Table::Task, "Milch"), named(Table::Task, "Dose")]));
    assert_eq!(f.column(Table::Task, "Milch", "list_id"), "Einkauf");
    assert_no_trace(&f);
}

/// What a draft took out of the workspace counts for nothing in there: not for undo, not for the times of the rows.
#[test]
fn what_was_withdrawn_does_not_show() {
    let (f, _, _, draft) = drafted();
    assert_eq!(f.latest_step(Origin::Agent, 0, None).unwrap(), None);
    assert_eq!(f.open_steps().unwrap().iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), [draft.step_id.as_str()]);
    assert!(matches!(f.undo(&draft.id), Err(Error::Undone(_))));
    assert_eq!(f.column(Table::Note, "Idee", "modified_at"), START);
    // the steps that made the note are gone, so its time comes from the oldest line that is left
    f.raw().execute("DELETE FROM step WHERE origin = 'user'", []).unwrap();
    let (step, _) = f.try_step(Origin::User, |e| set(e, Table::Note, "Idee", json!({"pinned": 1}))).unwrap();
    f.undo(&step).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "modified_at"), START);
}
