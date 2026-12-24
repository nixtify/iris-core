//! What needs a draft: the agent changes little directly, and more only where the person sees it first.

use super::*;
use crate::lists::{self, Target};
use crate::notes::note;
use crate::refusal;

/// `filled()` with ten more notes and a second list.
fn many() -> Fixture {
    let f = filled();
    f.user(|e| {
        for n in 0..10 {
            note(e, &format!("n{n}"), None)?;
        }
        list(e, "Baumarkt")?;
        task(e, "Seife", "Einkauf", None, None)
    });
    f
}

fn into_school(e: &mut Edit, id: &str) -> Result<()> {
    set(e, Table::Note, id, json!({"folder_id": "Schule"}))
}

#[test]
fn the_call_that_changes_the_fourth_row_needs_a_draft() {
    let f = many();
    let start = picture(&f);
    let step = begin_step(&f);
    f.edit_directly(&step, |e| into_school(e, "n0").and(into_school(e, "n1"))).unwrap();
    f.edit_directly(&step, |e| into_school(e, "n2")).unwrap();
    let three = picture(&f);
    // a row it has changed already is no further one
    f.edit_directly(&step, |e| set(e, Table::Note, "n2", json!({"title": "n2"})).and(set(e, Table::Note, "n2", json!({"pinned": 0})))).unwrap();
    assert_eq!(fault(f.edit_directly(&step, |e| into_school(e, "n3"))), DraftFault::Needed);
    assert_eq!(picture(&f), three, "the call has left nothing");

    let draft = f.begin_draft(&step, None).unwrap();
    assert_eq!(picture(&f), start);
    let open = f.open_draft(&draft.id).unwrap();
    open.edit(|e| into_school(e, "n3").and(into_school(e, "n4"))).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(picture(&f).1["note folder_id=\"Schule\""], ["n0", "n1", "n2", "n3", "n4"]);
}

#[test]
fn what_the_person_does_is_not_counted() {
    let f = many();
    f.user(|e| (0..10).try_for_each(|n| into_school(e, &format!("n{n}"))));
    let step = begin_step(&f);
    f.edit(&step, |e| (0..3).try_for_each(|n| e.delete(Table::Note, &format!("n{n}")))).unwrap();
    assert_eq!(fault(f.edit_directly(&step, |e| set(e, Table::Folder, "Mathe", json!({"name": "Rechnen"})))), DraftFault::Needed);
    let next = begin_step(&f);
    f.edit_directly(&next, |e| set(e, Table::Folder, "Mathe", json!({"name": "Rechnen"}))).unwrap();
}

/// Each of these changes one row and is made on top of three others.
#[test]
fn every_change_of_content_counts() {
    type Change<'a> = &'a dyn Fn(&mut Edit) -> refusal::Result<()>;
    let changes: [(&str, Change); 11] = [
        ("title", &|e| note::rename(e, "Idee", "Plan")),
        ("text", &|e| note::append(e, "Idee", "mehr")),
        ("passage", &|e| note::replace(e, "Idee", "Text", "Satz")),
        ("pin", &|e| note::set_pinned(e, "Idee", true)),
        ("tag", &|e| crate::tags::add(e, crate::tags::Owner::Note, "Brüche", "Eilig").map(drop)),
        ("tag taken", &|e| crate::tags::remove(e, crate::tags::Owner::Task, "Milch", "Eilig")),
        ("item", &|e| lists::item::update(e, "Milch", |content| content.title = "Hafermilch".into())),
        ("section", &|e| Ok(set(e, Table::Section, "Aldi", json!({"name": "Lidl"}))?)),
        ("parent", &|e| lists::item::move_to(e, "Dose", Target::List("Einkauf"))),
        ("list", &|e| lists::item::move_to(e, "Seife", Target::List("Baumarkt"))),
        ("deleted", &|e| note::delete(e, "Idee")),
    ];
    for (what, change) in changes {
        let f = many();
        let step = begin_step(&f);
        f.try_edit_directly(&step, change).unwrap_or_else(|e| panic!("{what}: {e}"));
        f.edit_directly(&step, |e| into_school(e, "n0").and(into_school(e, "n1"))).unwrap();
        assert_eq!(fault(f.edit_directly(&step, |e| into_school(e, "n2"))), DraftFault::Needed, "{what}");
    }
}

#[test]
fn new_rows_ticks_and_the_order_do_not_count() {
    let f = many();
    let step = begin_step(&f);
    f.edit_directly(&step, |e| (0..3).try_for_each(|n| into_school(e, &format!("n{n}")))).unwrap();
    f.try_edit_directly(&step, |e| {
        // new ones, also when they change again or get a tag
        for n in 0..5 {
            let id = note::create(e, Some("Schule"), "neu", "")?;
            note::append(e, &id, &n.to_string())?;
            crate::tags::add(e, crate::tags::Owner::Note, &id, "Eilig")?;
        }
        // ticks: two items
        assert_eq!(lists::item::complete(e, "Milch")?.len(), 2);
        lists::item::reopen(e, "Dose")?;
        note::reorder(e, "n9", Slot::First)?;
        note::reorder(e, "n5", Slot::After("n9"))
    })
    .unwrap();
}

/// All siblings get new numbers when there is no gap left, and the one that moved is the only one that did.
#[test]
fn moving_one_among_forty_that_are_renumbered_counts_one() {
    let f = filled();
    f.user(|e| (0..40).try_for_each(|n| note(e, &format!("n{n:02}"), Some("Schule")).map(drop)));
    f.raw().execute("UPDATE note SET position = rowid WHERE folder_id = 'Schule'", []).unwrap();
    let step = begin_step(&f);
    f.edit_directly(&step, |e| {
        into_school(e, "Idee")?;
        e.reorder(Table::Note, "Idee", Slot::After("n10"))?;
        e.reorder(Table::Note, "n30", Slot::First)
    })
    .unwrap();
    let renumbered: i64 = f.raw().query_row("SELECT count(DISTINCT row_id) FROM journal WHERE step_id = ?1", [&step], |r| r.get(0)).unwrap();
    assert!(renumbered >= 40, "{renumbered}");
    f.edit_directly(&step, |e| into_school(e, "Brüche").and(set(e, Table::Folder, "Mathe", json!({"name": "Rechnen"})))).unwrap();
    assert_eq!(fault(f.edit_directly(&step, |e| set(e, Table::Tag, "eilig", json!({"name": "Bald"})))), DraftFault::Needed);
}

#[test]
fn subtasks_that_go_along_to_another_list_do_not_count() {
    let f = many();
    f.user(|e| (0..5).try_for_each(|n| task(e, &format!("u{n}"), "Einkauf", None, Some("Dose")).map(drop)));
    let step = begin_step(&f);
    f.try_edit_directly(&step, |e| lists::item::move_to(e, "Milch", Target::List("Baumarkt"))).unwrap();
    assert_eq!(f.column(Table::Task, "u4", "list_id"), "Baumarkt");
    f.edit_directly(&step, |e| into_school(e, "n0").and(into_school(e, "n1"))).unwrap();
    // one that leaves its parent moves on its own
    assert!(f.try_edit_directly(&step, |e| lists::item::move_to(e, "u0", Target::List("Baumarkt"))).is_err());
    let step = begin_step(&f);
    f.edit_directly(&step, |e| into_school(e, "n2").and(into_school(e, "n3")).and(into_school(e, "n4"))).unwrap();
    assert!(f.try_edit_directly(&step, |e| lists::item::move_to(e, "u1", Target::List("Einkauf"))).is_err());
}

#[test]
fn a_large_passage_needs_a_draft() {
    let f = filled();
    let long = |n: usize| "ä".repeat(n / 2);
    let body = format!("{}\n{}\n{}", long(1_024), long(1_026), "Wort ".repeat(1_000));
    // 200 characters of two bytes, and one more
    let short = format!("{}{}", "ü".repeat(101), "ö".repeat(99));
    f.user(|e| {
        set(e, Table::Note, "Idee", json!({"body": body}))?;
        note(e, "kurz", None)?;
        set(e, Table::Note, "kurz", json!({"body": short}))?;
        set(e, Table::Note, "Brüche", json!({"body": format!("{short}.")}))
    });
    let step = begin_step(&f);
    let replace = |id: &'static str, passage: &str| f.try_edit_directly(&step, |e| note::replace(e, id, passage, "x"));
    let needed = |result: refusal::Result<()>| match result {
        Err(refusal::Error::Store(e)) => fault::<()>(Err(e)) == DraftFault::Needed,
        other => panic!("{other:?}"),
    };
    assert!(needed(replace("Idee", &long(1_026))), "more than 1,024 bytes");
    assert!(needed(replace("Brüche", &"ü".repeat(101))), "101 of 201");
    replace("Brüche", &format!("{}.", "ö".repeat(99))).unwrap();
    replace("kurz", &"ü".repeat(101)).unwrap();
    // what does not fit is refused for that, draft or not
    assert!(matches!(replace("Idee", &"y".repeat(2_000)), Err(refusal::Error::Refused(_))));
    f.try_edit(&step, |e| note::replace(e, "Idee", &format!("\n{}\n", long(1_026)), "\n")).unwrap();
    replace("Idee", &long(1_024)).unwrap();
}

#[test]
fn rewriting_lines_needs_a_draft() {
    let f = filled();
    let step = begin_step(&f);
    let rewritten = f.try_edit_directly(&step, |e| note::rewrite(e, "Idee", 1, 1, "x"));
    assert!(matches!(rewritten, Err(refusal::Error::Store(Error::Draft(DraftFault::Needed)))), "{rewritten:?}");
    assert_eq!(f.column(Table::Note, "Idee", "body"), "Text von Idee");
    f.try_edit(&step, |e| note::rewrite(e, "Idee", 1, 1, "x")).unwrap();
}

#[test]
fn while_another_preview_waits_the_call_does_not_run() {
    let f = many();
    let draft = previewed(&f, rebuild);
    let step = begin_step(&f);
    f.edit_directly(&step, |e| (0..3).try_for_each(|n| into_school(e, &format!("n{n}")))).unwrap();
    let before = picture(&f);
    assert_eq!(fault(f.edit_directly(&step, |e| into_school(e, "n3"))), DraftFault::Needed);
    assert_eq!(fault(f.begin_draft(&step, None)), DraftFault::Exists);
    assert_eq!(picture(&f), before);
    assert_eq!(f.draft().unwrap(), Some(draft));
}
