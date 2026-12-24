//! The tools of the module `tag` against the real store. Invented examples; now is Wednesday, 2026-11-18, 14:00 in Berlin.

mod workspace_room;

use iris_store::notes::{self, note};
use iris_store::tags::{self, Owner};
use serde_json::{json, Value};
use workspace_room::*;

/// Three notes that carry "Einkauf", one of them "Eikauf" too, and the tag "alt" that nobody uses.
fn tagged() -> Room {
    let r = room();
    r.by_hand(|e| {
        for title in ["Milch", "Brot", "Käse"] {
            let id = note::create(e, None, title, "")?;
            tags::add(e, Owner::Note, &id, "Einkauf")?;
            if title == "Käse" {
                tags::add(e, Owner::Note, &id, "Eikauf")?;
            }
        }
        tags::create(e, "alt", "").map(drop)
    });
    r
}

fn names_of(result: &Value) -> Vec<&str> {
    result["tags"].as_array().unwrap().iter().map(|t| t["tag"].as_str().unwrap()).collect()
}

fn tags_of(r: &Room, title: &str) -> Vec<String> {
    r.ws.try_read(notes::all).unwrap().into_iter().find(|(n, _)| n.title == title).unwrap().0.tags
}

#[test]
fn a_misspelt_tag_becomes_one_with_the_right_one_and_comes_back() {
    let mut r = tagged();
    let taken = r.call("tag.rename", json!({"tag": "eikauf", "name": "einkauf"}));
    assert_eq!(taken, json!({"ok": false, "error": "name_taken", "at": "name", "name": "Einkauf"}));
    let merged = r.call("tag.rename", json!({"tag": "eikauf", "name": "einkauf", "merge": true}));
    assert_eq!(merged, json!({"ok": true, "tag": "Einkauf", "notes": 3, "was": "eikauf", "merged": true}));
    assert_eq!(tags_of(&r, "Käse"), ["Einkauf"]);
    assert_eq!(r.undo()["ok"], true);
    assert_eq!(tags_of(&r, "Käse"), ["Eikauf", "Einkauf"]);
}

#[test]
fn a_tag_is_renamed_everywhere_also_in_its_own_spelling() {
    let mut r = tagged();
    assert_eq!(r.call("tag.rename", json!({"tag": "Einkauf", "name": "#einkauf"}))["tag"], "einkauf", "that is no other tag");
    let renamed = r.call("tag.rename", json!({"tag": "einkauf", "name": "Laden", "merge": true}));
    assert_eq!(renamed, json!({"ok": true, "tag": "Laden", "notes": 3, "was": "einkauf"}), "nothing to merge with");
    assert_eq!(r.call("tag.rename", json!({"tag": "gibt es nicht", "name": "x"})), json!({"ok": false, "error": "not_found", "at": "tag", "value": "gibt es nicht"}));
    assert_eq!(r.call("tag.rename", json!({"tag": "Laden", "name": "a, b"})), json!({"ok": false, "error": "text", "at": "name"}));
}

#[test]
fn what_nobody_uses_is_found_deleted_and_comes_back() {
    let mut r = tagged();
    let unused = r.call("tag.list", json!({"unused": true}));
    assert_eq!(unused, json!({"ok": true, "tags": [{"tag": "alt", "notes": 0}]}));
    let asked = r.asks("tag.delete", json!({"tags": ["#Alt", "alt", "eikauf"]})).unwrap();
    assert_eq!(Value::Object(asked.args.clone()), json!({"tags": ["alt", "Eikauf"]}), "each once, by its name");
    assert_eq!(Value::Object(asked.target.clone().unwrap().facts), json!({"used": [{"tag": "alt", "notes": 0}, {"tag": "Eikauf", "notes": 1}]}));
    assert_eq!(r.does(&asked)["ok"], true);
    assert_eq!(names_of(&r.call("tag.list", json!({}))), ["Einkauf"]);
    assert_eq!(r.notes().len(), 3, "the notes stay");
    assert_eq!(r.undo()["ok"], true);
    assert_eq!(r.call("tag.list", json!({}))["tags"].as_array().unwrap().len(), 3);
    assert_eq!(tags_of(&r, "Käse"), ["Eikauf", "Einkauf"]);
}

#[test]
fn a_yes_counts_for_as_many_notes_as_the_question_said() {
    let mut r = tagged();
    let asked = r.asks("tag.delete", json!({"tags": ["Eikauf"]})).unwrap();
    let id = r.id("Milch");
    r.call("note.tag", json!({"id": id, "add": ["Eikauf"]}));
    assert_eq!(r.does(&asked), json!({"ok": false, "error": "changed"}));
    assert_eq!(tags_of(&r, "Milch"), ["Eikauf", "Einkauf"]);
    assert_eq!(r.asks("tag.delete", json!({"tags": ["alt", "weg"]})).unwrap_err(), json!({"ok": false, "error": "not_found", "at": "tags[1]", "value": "weg"}));
}

#[test]
fn many_tags_come_in_parts() {
    let mut r = room();
    r.by_hand(|e| (0..200).try_for_each(|n| tags::create(e, &format!("Schlagwort {n}"), "").map(drop)));
    let first = r.call("tag.list", json!({}));
    assert_eq!((first["tags"].as_array().unwrap().len(), &first["more"]), (50, &json!(150)));
    let last = r.call("tag.list", json!({"skip": 190}));
    assert_eq!((last["tags"].as_array().unwrap().len(), last.get("more")), (10, None));
    assert!(names_of(&last).iter().all(|name| !names_of(&first).contains(name)));
}
