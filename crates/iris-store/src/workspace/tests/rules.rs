//! What a change is refused for. A refused change leaves nothing behind.

use super::*;

/// Runs `f` as a step and checks that it is refused for `expected` and changes nothing.
fn assert_refused(f: &Fixture, expected: &[Problem], change: impl FnOnce(&mut Edit) -> Result<()>) {
    let before = picture(f);
    assert_eq!(refused(f.try_step(Origin::Agent, change)), expected);
    assert_eq!(picture(f), before);
}

#[test]
fn names_are_unique_among_siblings_whatever_the_case() {
    let f = fixture();
    f.user(|e| {
        folder(e, "Übung", None)?;
        folder(e, "Schule", None)?;
        list(e, "Einkauf")?;
        section(e, "Aldi", "Einkauf")?;
        e.insert(Table::Tag, row(json!({"name": "Eilig"})))
    });
    let taken = |table, id: &str, name: &str| Problem { table, id: id.into(), name: name.into(), reason: Reason::NameTaken };
    let named = |table, id: &str, name: &str| (table, row(json!({"id": id, "name": name})));
    for (table, new) in [named(Table::Folder, "x", "ÜBUNG"), named(Table::List, "x", "einkauf"), named(Table::Tag, "x", "eilig")] {
        let name = new["name"].as_str().unwrap().to_string();
        assert_refused(&f, &[taken(table, "x", &name)], |e| e.insert(table, new).map(drop));
    }
    assert_refused(&f, &[taken(Table::Section, "x", "ALDI")], |e| {
        e.insert(Table::Section, row(json!({"id": "x", "list_id": "Einkauf", "name": "ALDI"}))).map(drop)
    });
    assert_refused(&f, &[taken(Table::Folder, "Schule", "übung")], |e| set(e, Table::Folder, "Schule", json!({"name": "übung"})));
    // elsewhere the name is free, and a row does not stand in its own way
    f.user(|e| {
        e.insert(Table::Folder, row(json!({"parent_id": "Schule", "name": "Übung"})))?;
        list(e, "Baumarkt")?;
        e.insert(Table::Section, row(json!({"list_id": "Baumarkt", "name": "Aldi"})))?;
        set(e, Table::Folder, "Übung", json!({"name": "ÜBUNG"}))
    });
}

/// How names compare is [`crate::text::fold_name`]'s; this holds that the workspace uses it.
#[test]
fn names_that_look_the_same_are_the_same() {
    let f = fixture();
    let add = |name: &str| f.try_step(Origin::Agent, |e| e.insert(Table::Folder, row(json!({"id": name, "name": name}))));
    add("Straße").unwrap();
    add("Caf\u{e9}").unwrap();
    for taken in ["STRASSE", "Cafe\u{301}"] {
        assert_eq!(refused(add(taken)), [problem(Table::Folder, taken, Reason::NameTaken)]);
    }
    add("Cafe").unwrap();
}

#[test]
fn two_rows_can_swap_names_in_one_change() {
    let f = fixture();
    f.user(|e| folder(e, "a", None).and(folder(e, "b", None)));
    let start = picture(&f);
    let (step, _) = f.agent(|e| {
        set(e, Table::Folder, "a", json!({"name": "b"}))?;
        set(e, Table::Folder, "b", json!({"name": "a"}))
    });
    assert_eq!(f.column(Table::Folder, "a", "name"), "b");
    f.undo(&step).unwrap();
    assert_eq!(picture(&f), start);
}

#[test]
fn trees_have_no_cycle() {
    let f = fixture();
    f.user(|e| {
        folder(e, "a", None)?;
        folder(e, "b", Some("a"))?;
        folder(e, "c", Some("b"))?;
        list(e, "L")?;
        task(e, "t", "L", None, None)?;
        task(e, "u", "L", None, Some("t"))
    });
    assert_refused(&f, &[problem(Table::Folder, "a", Reason::Cycle)], |e| set(e, Table::Folder, "a", json!({"parent_id": "c"})));
    assert_refused(&f, &[problem(Table::Folder, "a", Reason::Cycle)], |e| set(e, Table::Folder, "a", json!({"parent_id": "a"})));
    assert_refused(&f, &[problem(Table::Task, "t", Reason::Cycle)], |e| set(e, Table::Task, "t", json!({"parent_id": "u"})));
}

#[test]
fn a_task_shares_the_list_with_its_section_and_parent() {
    let f = fixture();
    f.user(|e| {
        list(e, "L")?;
        list(e, "M")?;
        section(e, "Aldi", "L")?;
        task(e, "t", "L", Some("Aldi"), None)?;
        task(e, "u", "L", None, Some("t"))
    });
    let other = |id: &str, column| problem(Table::Task, id, Reason::OtherList { column });
    // the task leaves without its section and its subtask, the subtask without its parent, the section without its task
    assert_refused(&f, &[other("t", "section_id"), other("u", "parent_id")], |e| set(e, Table::Task, "t", json!({"list_id": "M"})));
    assert_refused(&f, &[other("u", "parent_id")], |e| set(e, Table::Task, "u", json!({"list_id": "M"})));
    assert_refused(&f, &[other("t", "section_id")], |e| set(e, Table::Section, "Aldi", json!({"list_id": "M"})));
    f.agent(|e| {
        set(e, Table::Task, "t", json!({"list_id": "M", "section_id": null}))?;
        set(e, Table::Task, "u", json!({"list_id": "M"}))
    });
}

#[test]
fn references_point_at_rows_and_rows_in_use_stay() {
    let f = fixture();
    f.user(|e| folder(e, "Schule", None).and(note(e, "Mathe", Some("Schule"))));
    assert_refused(&f, &[problem(Table::Note, "x", Reason::Missing { column: "folder_id" })], |e| note(e, "x", Some("weg")).map(drop));
    assert_refused(&f, &[problem(Table::Note, "Mathe", Reason::Missing { column: "folder_id" })], |e| {
        set(e, Table::Note, "Mathe", json!({"folder_id": "weg"}))
    });
    let used = problem(Table::Folder, "Schule", Reason::UsedBy { table: Table::Note, id: "Mathe".into() });
    assert_refused(&f, &[used], |e| e.delete(Table::Folder, "Schule"));
}

#[test]
fn values_keep_the_rules_of_the_schema() {
    let f = fixture();
    f.user(|e| list(e, "L"));
    let long = |n| "ü".repeat(n);
    let bad = [
        (Table::Folder, json!({"name": "Schule/Mathe"}), "folder_name"),
        (Table::Folder, json!({"name": ""}), "folder_name"),
        (Table::Folder, json!({"name": "a", "sort": "due"}), "folder_sort"),
        (Table::List, json!({"name": long(81)}), "list_name"),
        (Table::Note, json!({"title": long(201)}), "note_title"),
        (Table::Note, json!({"title": null}), "note.title"),
        (Table::Note, json!({"title": "a", "pinned": 2}), "note_pinned"),
        (Table::Tag, json!({"name": long(41)}), "tag_name"),
        (Table::Place, json!({"name": "Schule", "lat": 52.5}), "place_coordinates"),
        (Table::Task, json!({"title": "a", "list_id": "L", "priority": 4}), "task_priority"),
        (Table::Task, json!({"title": "a", "list_id": "L", "due_date": "2027-02-30"}), "task_due_date"),
        (Table::Task, json!({"title": "a", "list_id": "L", "due_date": "now"}), "task_due_date"),
        (Table::Task, json!({"title": "a", "list_id": "L", "due_date": "2027-2-3"}), "task_due_date"),
        (Table::Task, json!({"title": "a", "list_id": "L", "due_date": "2027-02-03", "due_time": "now", "due_zone": "Europe/Berlin"}), "task_due_time"),
        (Table::Task, json!({"title": "a", "list_id": "L", "due_time": "08:00", "due_zone": "Europe/Berlin"}), "task_due_time"),
        (Table::Task, json!({"title": "a", "list_id": "L", "due_date": "2027-02-03", "due_time": "24:00", "due_zone": "Europe/Berlin"}), "task_due_time"),
        (Table::Task, json!({"title": "a", "list_id": "L", "due_date": "2027-02-03", "due_time": "08:00"}), "task_due_zone"),
        (Table::Task, json!({"title": "a", "list_id": "L", "quantity": 0}), "task_quantity"),
        (Table::Task, json!({"title": "a", "list_id": "L", "remark": long(201)}), "task_remark"),
    ];
    for (table, new, expected) in bad {
        match f.try_step(Origin::Agent, |e| e.insert(table, row(new.clone()))) {
            Err(Error::Invalid { rule }) => assert_eq!(rule, expected, "{new}"),
            other => panic!("{new}: {other:?}"),
        }
    }
    f.agent(|e| {
        e.insert(Table::Folder, row(json!({"name": long(80)})))?;
        e.insert(Table::Task, row(json!({"title": long(500), "list_id": "L", "due_date": "2028-02-29", "due_time": "08:05", "due_zone": "Europe/Berlin",
            "quantity": 1.5, "unit": "kg"})))
    });
}

#[test]
fn columns_of_the_store_and_unknown_ones_cannot_be_set() {
    let f = fixture();
    f.user(|e| note(e, "a", None));
    for column in ["position", "farbe", "doc"] {
        let new = f.try_step(Origin::Agent, |e| e.insert(Table::Note, row(json!({"title": "x", column: 1}))));
        assert!(matches!(&new, Err(Error::Column { column: c, .. }) if c == column), "{new:?}");
    }
    for column in ["position", "farbe", "id", "created_at", "modified_at"] {
        let changed = f.try_step(Origin::Agent, |e| set(e, Table::Note, "a", json!({column: 1})));
        assert!(matches!(&changed, Err(Error::Column { column: c, .. }) if c == column), "{changed:?}");
    }
    let twice = f.try_step(Origin::Agent, |e| note(e, "a", None));
    assert!(matches!(twice, Err(Error::Exists { table: Table::Note, .. })), "{twice:?}");
}

/// STRICT would turn the number into a text on its own, and the journal would not know the row.
#[test]
fn ids_are_texts() {
    let f = fixture();
    f.user(|e| {
        note(e, "a", None)?;
        folder(e, "4711", None)
    });
    let bad = [
        (Table::Note, json!({"id": 4711, "title": "x"}), "note.id"),
        (Table::Note, json!({"id": null, "title": "x"}), "note.id"),
        (Table::Note, json!({"id": "", "title": "x"}), "note.id"),
        (Table::NoteTag, json!({"note_id": "a", "tag_id": 1}), "note_tag.tag_id"),
        (Table::NoteTag, json!({"note_id": "a"}), "note_tag.tag_id"),
        (Table::Note, json!({"title": "x", "folder_id": 4711}), "note.folder_id"),
    ];
    let before = picture(&f);
    let refused_by = |result: Result<()>, expected: &str| match result {
        Err(Error::Invalid { rule }) => assert_eq!(rule, expected),
        other => panic!("{expected}: {other:?}"),
    };
    for (table, new, expected) in bad {
        refused_by(f.try_step(Origin::Import, |e| e.insert(table, row(new))).map(drop), expected);
    }
    refused_by(f.try_step(Origin::Import, |e| set(e, Table::Note, "a", json!({"folder_id": 4711}))).map(drop), "note.folder_id");
    assert_eq!(picture(&f), before);
}
