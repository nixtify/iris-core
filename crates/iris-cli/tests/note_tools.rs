//! The tools of the module `note` against the real store: what a model sends, what it reads back, and what stands in the
//! notes then. Invented examples; now is Wednesday, 2026-11-18, 14:00 in Berlin.

mod workspace_room;

use iris_store::notes::{self, note, Sort};
use iris_store::tags;
use serde_json::{json, Value};
use workspace_room::*;

/// "Schule/Mathe" with "Formeln" and "Hausaufgaben", "Radtour" beside them in "Schule", "Milch" in the inbox.
fn school() -> Room {
    let mut r = room();
    r.call("note.create_folder", json!({"folder": "Schule/Mathe"}));
    r.call("note.create", json!({"title": "Milch"}));
    r.call("note.create", json!({"title": "Formeln", "folder": "Schule/Mathe", "text": "Kreis: U = 2πr\nKugel: V = 4/3πr³"}));
    r.call("note.create", json!({"title": "Hausaufgaben", "folder": "Schule/Mathe"}));
    r.call("note.create", json!({"title": "Radtour", "folder": "Schule"}));
    r
}

fn titles(notes: &Value) -> Vec<&str> {
    notes.as_array().into_iter().flatten().map(|n| n["title"].as_str().unwrap()).collect()
}

fn text_of(r: &Room, title: &str) -> String {
    r.ws.try_read(notes::all).unwrap().into_iter().find(|(n, _)| n.title == title).unwrap().1
}

#[test]
fn the_tree_shows_folders_with_their_notes_and_no_texts() {
    let mut r = school();
    let tree = r.call("note.tree", json!({}));
    assert_eq!((&tree["ok"], &tree["total"], tree.get("notes")), (&json!(true), &json!(4), None));
    let folders: Vec<(&str, u64, Vec<&str>)> = tree["folders"].as_array().unwrap().iter().map(|f| (f["path"].as_str().unwrap(), f["total"].as_u64().unwrap(), titles(&f["notes"]))).collect();
    assert_eq!(folders.len(), 3, "{tree}");
    assert!(folders.contains(&("Eingang", 1, vec!["Milch"])), "{tree}");
    assert!(folders.iter().any(|(path, total, notes)| (*path, *total, &notes[..]) == ("Schule", 3, &["Radtour"])), "{tree}");
    assert!(!tree.to_string().contains("Kugel"));
    let maths = r.call("note.tree", json!({"folder": "schule/mathe"}));
    assert_eq!((&maths["folder"], &maths["total"]), (&json!("Schule/Mathe"), &json!(2)), "the real path");
    let flat = r.call("note.tree", json!({"depth": 1}));
    assert_eq!(flat["folders"].as_array().map(Vec::len), Some(2), "{flat}");
    assert_eq!(r.call("note.tree", json!({"folder": "Schule/Bio"})), json!({"ok": false, "error": "not_found", "at": "folder", "value": "Bio"}));
}

#[test]
fn a_large_tree_is_cut_and_says_by_how_much() {
    let mut r = room();
    r.by_hand(|e| (0..250).try_for_each(|n| note::create(e, None, &format!("Notiz {n}"), "").map(drop)));
    let first = r.call("note.tree", json!({}));
    assert_eq!((first["notes"].as_array().unwrap().len(), &first["more"], &first["total"]), (200, &json!(50), &json!(250)));
    let rest = r.call("note.tree", json!({"skip": 200}));
    assert_eq!((rest["notes"].as_array().unwrap().len(), rest.get("more")), (50, None));
}

#[test]
fn the_search_finds_words_tags_and_both() {
    let mut r = school();
    let id = r.id("Radtour");
    r.call("note.tag", json!({"id": id, "add": ["Sommer"]}));
    let found = r.call("note.search", json!({"query": "kugel"}));
    assert_eq!(titles(&found["notes"]), ["Formeln"]);
    assert_eq!(found["notes"][0]["folder"], "Schule/Mathe");
    assert!(found["notes"][0]["found"].as_str().unwrap().contains("Kugel: V"), "{found}");
    assert_eq!(titles(&r.call("note.search", json!({"tag": "sommer"}))["notes"]), ["Radtour"]);
    assert_eq!(titles(&r.call("note.search", json!({"query": "rad", "tag": "Sommer"}))["notes"]), ["Radtour"]);
    assert_eq!(r.call("note.search", json!({"query": "Formeln", "tag": "Sommer"})), json!({"ok": true, "notes": []}));
    assert_eq!(r.call("note.search", json!({})), json!({"ok": false, "error": "missing_field", "at": "query"}));
    r.by_hand(|e| (0..25).try_for_each(|n| note::create(e, None, &format!("Kuchen {n}"), "").map(drop)));
    let many = r.call("note.search", json!({"query": "Kuchen"}));
    assert_eq!((many["notes"].as_array().unwrap().len(), &many["more"]), (20, &json!(5)));
    assert_eq!(r.call("note.search", json!({"query": "Formeln zu"}))["left_out"], json!(["zu"]), "found without the short word, and it says so");
}

#[test]
fn a_note_is_read_in_parts_and_its_text_can_be_edited_as_it_came() {
    let mut r = room();
    let lines: Vec<String> = (1..=900).map(|n| format!("- Zeile {n}")).collect();
    r.by_hand(|e| note::create(e, None, "Lang", &lines.join("\n")).map(drop));
    let id = r.id("Lang");
    let first = r.call("note.read", json!({"id": id}));
    assert_eq!((&first["lines"], &first["more"], first.get("first")), (&json!(900), &json!(500), None));
    assert!(first["text"].as_str().unwrap().ends_with("- Zeile 400\n"));
    let last = r.call("note.read", json!({"id": id, "first": 801}));
    assert_eq!((&last["first"], last.get("more")), (&json!(801), None));
    assert!(last["text"].as_str().unwrap().starts_with("- Zeile 801\n"));
    let edited = r.call("note.edit", json!({"id": id, "old": "- Zeile 899\n- Zeile 900", "new": "Ende."}));
    assert_eq!((&edited["ok"], &edited["title"]), (&json!(true), &json!("Lang")));
    assert!(text_of(&r, "Lang").ends_with("- Zeile 898\nEnde."));
    assert_eq!(r.call("note.read", json!({"id": "zzzz"})), json!({"ok": false, "error": "not_found", "at": "id", "value": "zzzz"}));
}

#[test]
fn an_edit_that_fits_nowhere_or_twice_changes_nothing() {
    let mut r = room();
    r.call("note.create", json!({"title": "Einkauf", "text": "Milch\nBrot\nMilch"}));
    let id = r.id("Einkauf");
    assert_eq!(r.call("note.edit", json!({"id": id, "old": "Käse", "new": "Quark"})), json!({"ok": false, "error": "not_found", "at": "old", "value": "Käse"}));
    let twice = r.call("note.edit", json!({"id": id, "old": "Milch", "new": "Hafermilch"}));
    assert_eq!((&twice["error"], &twice["at"], &twice["count"]), (&json!("ambiguous"), &json!("old"), &json!(2)));
    assert_eq!(text_of(&r, "Einkauf"), "Milch\nBrot\nMilch");
    r.call("note.edit", json!({"id": id, "old": "\nBrot", "new": ""}));
    r.call("note.append", json!({"id": id, "text": "- [ ] Eier"}));
    assert_eq!(text_of(&r, "Einkauf"), "Milch\nMilch\n- [ ] Eier");
}

#[test]
fn a_note_goes_where_the_call_says_and_nowhere_else() {
    let mut r = school();
    let missing = r.call("note.create", json!({"title": "Zellen", "folder": "Schule/Bio"}));
    assert_eq!((&missing["error"], &missing["at"]), (&json!("not_found"), &json!("folder")), "no folder is made by the way");
    assert!(!r.notes().contains(&"Zellen".to_string()));
    let id = r.id("Milch");
    let moved = r.call("note.move", json!({"id": id, "folder": "Schule"}));
    assert_eq!((&moved["folder"], &moved["was"]), (&json!("Schule"), &json!("Eingang")));
    let top = r.call("note.move", json!({"id": id}));
    assert_eq!((top.get("folder"), &top["was"]), (None, &json!("Schule")));
    let renamed = r.call("note.rename", json!({"id": id, "title": "Hafermilch: 2 Liter?"}));
    assert_eq!((&renamed["title"], &renamed["was"]), (&json!("Hafermilch: 2 Liter?"), &json!("Milch")));
    assert_eq!(r.call("note.pin", json!({"id": id, "pinned": true}))["pinned"], true);
    assert_eq!(r.call("note.pin", json!({"id": id, "pinned": false})).get("pinned"), None);
}

#[test]
fn a_new_place_in_a_sorted_folder_is_kept_and_the_result_says_that_nobody_sees_it() {
    let mut r = school();
    let (formulas, homework) = (r.id("Formeln"), r.id("Hausaufgaben"));
    let order = |r: &mut Room| {
        let tree = r.call("note.tree", json!({"folder": "Schule/Mathe"}));
        titles(&tree["notes"]).into_iter().map(str::to_string).collect::<Vec<_>>()
    };
    r.call("note.sort_folder", json!({"folder": "Schule/Mathe", "by": "manual"}));
    assert_eq!(r.call("note.reorder", json!({"id": homework})).get("sorted_by"), None);
    assert_eq!(order(&mut r), ["Hausaufgaben", "Formeln"]);
    r.call("note.reorder", json!({"id": homework, "after": formulas}));
    assert_eq!(order(&mut r), ["Formeln", "Hausaufgaben"]);
    let sorted = r.call("note.sort_folder", json!({"folder": "Schule/Mathe", "by": "name", "descending": true}));
    assert_eq!(sorted, json!({"ok": true, "folder": "Schule/Mathe", "by": "name", "descending": true}));
    assert_eq!(r.call("note.reorder", json!({"id": formulas}))["sorted_by"], "name");
    assert_eq!(order(&mut r), ["Hausaufgaben", "Formeln"]);
}

#[test]
fn a_tag_nobody_had_is_named_as_new() {
    let mut r = school();
    let (radtour, milk) = (r.id("Radtour"), r.id("Milch"));
    let first = r.call("note.tag", json!({"id": radtour, "add": ["#Sommer", "C++"]}));
    assert_eq!((&first["tags"], &first["new_tags"]), (&json!(["C++", "Sommer"]), &json!(["Sommer", "C++"])));
    let second = r.call("note.tag", json!({"id": milk, "add": ["sommer"]}));
    assert_eq!((&second["tags"], second.get("new_tags")), (&json!(["Sommer"]), None));
    let less = r.call("note.tag", json!({"id": radtour, "remove": ["C++"]}));
    assert_eq!(less["tags"], json!(["Sommer"]));
    assert_eq!(r.call("note.tag", json!({"id": radtour})), json!({"ok": false, "error": "missing_field", "at": "add"}));
    assert_eq!(r.call("note.tag", json!({"id": radtour, "add": ["a", "b, c"]})), json!({"ok": false, "error": "text", "at": "add[1]"}));
    let missing = r.call("note.tag", json!({"id": radtour, "add": ["neu"], "remove": ["gibt es nicht"]}));
    assert_eq!((&missing["error"], &missing["at"]), (&json!("not_found"), &json!("remove[0]")));
    assert!(r.ws.try_read(|r| tags::find(r, "neu")).unwrap().is_none(), "all of a call or nothing");
}

#[test]
fn folders_are_made_with_those_above_renamed_and_moved() {
    let mut r = room();
    let made = r.call("note.create_folder", json!({"folder": "Reisen/2027/Norwegen"}));
    assert_eq!(made, json!({"ok": true, "folder": "Reisen/2027/Norwegen", "also_created": ["Reisen", "Reisen/2027"]}));
    let again = r.call("note.create_folder", json!({"folder": "reisen/2027"}));
    assert_eq!(again, json!({"ok": false, "error": "name_taken", "at": "folder", "name": "Reisen/2027"}));
    let renamed = r.call("note.rename_folder", json!({"folder": "Reisen/2027", "name": "Sommer"}));
    assert_eq!(renamed, json!({"ok": true, "folder": "Reisen/Sommer", "was": "Reisen/2027"}));
    let moved = r.call("note.move_folder", json!({"folder": "Reisen/Sommer/Norwegen"}));
    assert_eq!(moved, json!({"ok": true, "folder": "Norwegen", "was": "Reisen/Sommer/Norwegen"}));
    let round = r.call("note.move_folder", json!({"folder": "Reisen", "into": "Reisen/Sommer"}));
    assert_eq!((&round["error"], &round["at"]), (&json!("cycle"), &json!("into")), "{round}");
    r.call("note.create_folder", json!({"folder": "Reisen/Norwegen"}));
    let twice = r.call("note.move_folder", json!({"folder": "Norwegen", "into": "Reisen"}));
    assert_eq!((&twice["error"], &twice["at"]), (&json!("name_taken"), &json!("into")), "{twice}");
    let slash = r.call("note.rename_folder", json!({"folder": "Norwegen", "name": "a/b"}));
    assert_eq!((&slash["ok"], &slash["at"]), (&json!(false), &json!("name")), "{slash}");
}

#[test]
fn the_question_before_a_deletion_says_what_goes() {
    let mut r = school();
    let note = r.asks("note.delete", json!({"id": r.id("Formeln")})).unwrap();
    assert_eq!(Value::Object(note.target.unwrap().facts), json!({"title": "Formeln", "folder": "Schule/Mathe", "text": "Kreis: U = 2πr"}));
    let folder = r.asks("note.delete_folder", json!({"folder": "schule"})).unwrap();
    assert_eq!(Value::Object(folder.args.clone()), json!({"folder": "Schule"}), "the real name");
    assert_eq!(Value::Object(folder.target.clone().unwrap().facts), json!({"folder": "Schule", "notes": 3, "folders": 1}));
    assert_eq!(r.asks("note.delete", json!({"id": "zzzz"})).unwrap_err()["error"], "not_found", "nobody is asked about nothing");
    let gone = r.does(&folder);
    assert_eq!(gone, json!({"ok": true, "folder": "Schule", "notes": 3, "folders": 1}));
    assert_eq!(r.notes(), ["Milch"]);
    assert_eq!(r.undo()["ok"], true);
    assert_eq!(r.notes().len(), 4);
}

#[test]
fn a_yes_counts_for_what_the_question_showed() {
    let mut r = school();
    let deletes = |r: &mut Room| [r.asks("note.delete", json!({"id": r.id("Formeln")})).unwrap(), r.asks("note.delete_folder", json!({"folder": "Schule"})).unwrap()];
    let asked = deletes(&mut r);
    r.later(1);
    r.by_hand(|e| {
        let id = notes::all(e)?.into_iter().find(|(n, _)| n.title == "Formeln").unwrap().0.id;
        note::append(e, &id, "Kegel")
    });
    for action in &asked {
        assert_eq!(r.does(action), json!({"ok": false, "error": "changed"}), "{}", action.id);
    }
    assert_eq!(r.notes().len(), 4);
    let asked = deletes(&mut r);
    r.by_hand(|e| {
        let school = notes::folder::child(e, None, "Schule")?.unwrap();
        notes::folder::delete(e, &school, true).map(drop)
    });
    for action in &asked {
        assert_eq!(r.does(action), json!({"ok": false, "error": "not_found"}), "{}", action.id);
    }
}

/// What came into the folder while the question was open is not deleted with it.
#[test]
fn a_note_that_came_into_the_folder_since_then_is_not_deleted() {
    let mut r = school();
    let asked = r.asks("note.delete_folder", json!({"folder": "Schule"})).unwrap();
    r.call("note.create", json!({"title": "Neu", "folder": "Schule/Mathe"}));
    assert_eq!(r.does(&asked)["error"], "changed");
    assert_eq!(r.notes().len(), 5);
}

/// Notes without a folder make the inbox anew, and its name must be free when the deletion is undone.
#[test]
fn the_inbox_is_emptied_and_what_was_in_it_comes_back_after_the_next_note() {
    let mut r = school();
    let asked = r.asks("note.delete_folder", json!({"folder": "Eingang"})).unwrap();
    let emptied = json!({"folder": "Eingang", "notes": 1, "stays": true});
    assert_eq!(Value::Object(asked.target.clone().unwrap().facts), emptied);
    // in two requests
    assert_eq!(r.does(&asked)["stays"], true);
    r.call("note.create", json!({"title": "Neu"}));
    assert_eq!((r.undo()["ok"].clone(), r.undo()["ok"].clone()), (json!(true), json!(true)));
    assert_eq!(titles(&r.call("note.tree", json!({"folder": "Eingang"}))["notes"]), ["Milch"]);
    // and in one
    let asked = r.asks("note.delete_folder", json!({"folder": "Eingang"})).unwrap();
    let step = r.step();
    assert_eq!(r.s.engine.within(step, |engine| engine.execute_checked(&asked, "de", true)).tool_result()["ok"], true);
    r.act(step, "note.create", json!({"title": "Neu"}));
    assert!(!r.notes().contains(&"Milch".to_string()));
    assert_eq!(r.undo()["ok"], true);
    assert_eq!(titles(&r.call("note.tree", json!({"folder": "Eingang"}))["notes"]), ["Milch"]);
}

/// A name is no id, and another note under the same name is not the one the question was about.
#[test]
fn only_the_note_that_was_asked_about_is_deleted() {
    let mut r = room();
    r.call("note.create", json!({"title": "Zahlencode Fahrradschloss"}));
    for name in ["Zahl", "Zahlencode"] {
        assert_eq!(r.asks("note.delete", json!({"id": name})).unwrap_err(), json!({"ok": false, "error": "not_found", "at": "id", "value": name}));
    }
    let asked = r.asks("note.delete", json!({"id": r.id("Zahlencode Fahrradschloss")})).unwrap();
    r.by_hand(|e| {
        let id = notes::all(e)?.remove(0).0.id;
        note::delete(e, &id)?;
        note::create(e, None, "Zahlencode Fahrradschloss", "").map(drop)
    });
    assert_eq!(r.does(&asked), json!({"ok": false, "error": "not_found"}));
    assert_eq!(r.notes(), ["Zahlencode Fahrradschloss"]);
}

#[test]
fn all_notes_are_those_the_question_counted() {
    let mut r = school();
    assert!(r.s.say("Lösche alle Notizen").text.contains('4'));
    r.by_hand(|e| note::create(e, None, "Eben erst geschrieben", "").map(drop));
    r.s.say("Ja");
    assert_eq!(r.notes(), ["Eben erst geschrieben"]);
}

/// The question names only the title, so the text has to be the same as well.
#[test]
fn offline_a_yes_spares_a_note_whose_text_was_changed_since_the_question() {
    for (question, left) in [("Lösche die Notiz Formel", 4), ("Lösche alle Notizen", 1)] {
        let mut r = school();
        assert_eq!(r.s.say(question).kind, iris_core::ReplyKind::Question);
        r.by_hand(|e| {
            let id = notes::all(e)?.into_iter().find(|(n, _)| n.title == "Formeln").unwrap().0.id;
            note::append(e, &id, "Kegel")
        });
        r.s.say("Ja");
        assert_eq!(r.notes().len(), left, "{question}");
        assert!(text_of(&r, "Formeln").ends_with("Kegel"), "{question}");
    }
}

/// Nothing in the sentence tells them apart, so none is deleted. When they say the same, either will do.
#[test]
fn offline_two_notes_of_one_name_are_only_deleted_at_once_when_they_say_the_same() {
    for (second, left) in [("Montag Physik", 2), ("Montag Mathe", 1)] {
        let mut r = room();
        for (folder, text) in [("Schule", "Montag Mathe"), ("Arbeit", second)] {
            r.call("note.create_folder", json!({"folder": folder}));
            r.call("note.create", json!({"title": "Termine", "folder": folder, "text": text}));
        }
        let said = r.s.say("Lösche die Notiz Termine");
        assert_eq!((said.kind == iris_core::ReplyKind::Question, r.notes().len()), (left == 2, left), "{}", said.text);
        if left == 2 {
            assert_eq!(r.s.say("Termine").kind, iris_core::ReplyKind::Failed);
            assert_eq!(r.notes().len(), 2);
        }
    }
}

#[test]
fn without_a_workspace_every_tool_says_so() {
    let mut r = room();
    r.s.engine = iris_skills::engine(r.s.host.clone(), r.s.store.clone()).unwrap();
    for (action, args) in [("note.tree", json!({})), ("note.create", json!({"title": "Milch"})), ("tag.list", json!({}))] {
        assert_eq!(r.call(action, args), json!({"ok": false, "error": "unavailable"}), "{action}");
    }
    assert_eq!(r.asks("note.delete", json!({"id": "k7m2"})).unwrap_err()["error"], "unavailable");
    let said = r.s.say("Notiere Milch");
    assert_eq!((said.kind, said.error), (iris_core::ReplyKind::Failed, Some("unavailable")), "{}", said.text);
}

#[test]
fn the_folders_order_is_shown_as_it_is_set() {
    let mut r = room();
    r.by_hand(|e| notes::folder::create(e, None, "Rezepte", Sort::default()).map(drop));
    for title in ["Zitronenkuchen", "Apfelkuchen"] {
        r.call("note.create", json!({"title": title, "folder": "Rezepte"}));
    }
    r.call("note.sort_folder", json!({"folder": "Rezepte", "by": "name"}));
    assert_eq!(titles(&r.call("note.tree", json!({"folder": "Rezepte"}))["notes"]), ["Apfelkuchen", "Zitronenkuchen"]);
}

/// The skill that asked is another one by then.
#[test]
fn a_question_that_is_open_when_the_workspace_is_opened_is_dropped() {
    let mut r = room();
    r.s.say("Notiere etwas");
    assert!(r.s.engine.has_question());
    iris_skills::open_workspace(&mut r.s.engine, r.ws.clone(), 0).unwrap();
    assert!(!r.s.engine.has_question());
    r.s.say("Notiere Milch");
    assert_eq!(r.notes(), ["Milch"]);
}
