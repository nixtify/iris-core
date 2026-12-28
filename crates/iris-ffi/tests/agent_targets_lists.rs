//! Deleting list entries through the whole tool loop: the question names the real one, several that fit are asked back
//! about, and the yes counts for what was there at the question and nothing else. As `agent_targets.rs` has it for
//! messages and reminders, and `iris-cli`'s `note_tools.rs` for notes; the list tools of the new store (roadmap 2.4b)
//! must keep these cases.
//! Invented examples.

mod common;

use common::*;
use iris_core::{Entry, EntryKind};
use iris_ffi::IrisCore;
use serde_json::{json, Value};
use std::sync::Arc;

fn item(id: &str, list: &str, title: &str) -> Value {
    let mut entry = Entry::new(id.into(), EntryKind::ListItem, title, NOW, "Europe/Berlin");
    entry.collection = list.into();
    serde_json::to_value(entry).unwrap()
}

fn ticked(mut item: Value) -> Value {
    item["pending"] = json!(false);
    item
}

fn keep(fake: &Fake, entries: &[Value]) {
    fake.0.lock().unwrap().entries = entries.to_vec();
}

fn ids(fake: &Fake) -> Vec<String> {
    fake.0.lock().unwrap().entries.iter().map(|e| e["id"].as_str().unwrap().to_string()).collect()
}

/// The model makes the call `name` while the phone keeps `entries`. Gives what the app gets.
fn call(name: &str, args: Value, entries: &[Value]) -> (Arc<IrisCore>, Fake, Value) {
    let (core, fake) = asked(name, args, vec![]);
    keep(&fake, entries);
    let r = turn(&core, "Lösch das");
    assert_eq!(ids(&fake).len(), entries.len(), "nothing is deleted before the yes: {r}");
    (core, fake, r)
}

/// The user is asked with exactly `args`.
fn asks(r: &Value, args: Value) {
    assert_eq!((&r["kind"], &r["args"]), (&json!("confirm"), &args), "{r}");
}

/// Nobody is asked, nothing is done, and the model reads `result`.
fn tells(core: &IrisCore, fake: &Fake, r: &Value, result: Value) {
    assert_eq!((&r["kind"], r["done"].as_array().unwrap().len(), open(core).len()), (&json!("answer"), 0, 0), "{r}");
    assert_eq!(told(fake), result);
}

#[test]
fn what_was_changed_after_the_question_about_all_stays() {
    let (core, fake, _) = call("list_clear", json!({"list": "Einkauf"}), &[item("l1", "Einkauf", "Milch"), item("l2", "Einkauf", "Brot")]);
    keep(&fake, &[item("l1", "Einkauf", "Milch 2 Liter"), item("l2", "Einkauf", "Brot")]);
    yes(&core);
    assert_eq!((ids(&fake), told(&fake)), (vec!["l1".to_string()], json!({"ok": true, "list": "Einkauf", "deleted": 1, "left": 1})));
    // the list has another name by now
    let (core, fake, _) = call("list_clear", json!({"list": "Einkauf"}), &[item("l1", "Einkauf", "Milch")]);
    keep(&fake, &[item("l1", "Wocheneinkauf", "Milch")]);
    yes(&core);
    assert_eq!((ids(&fake).len(), told(&fake)), (1, json!({"ok": false, "error": "not_found", "lists": [{"list": "Wocheneinkauf"}]})));
}

#[test]
fn an_entry_is_asked_about_with_its_whole_name_and_its_list() {
    let entries = [item("l1", "Einkaufsliste", "Hafermilch"), item("l2", "Baumarkt", "Schrauben"), ticked(item("l3", "Einkaufsliste", "Milch"))];
    for args in [json!({"item": "milch"}), json!({"item": "milch", "list": "Einkaufsliste"}), json!({"item": "milch", "list": "einkauf"})] {
        let (core, fake, r) = call("list_remove", args, &entries);
        asks(&r, json!({"item": "Hafermilch", "list": "Einkaufsliste"}));
        yes(&core);
        assert_eq!((ids(&fake), &told(&fake)["ok"]), (vec!["l2".to_string(), "l3".to_string()], &json!(true)));
    }
}

#[test]
fn the_yes_deletes_the_entry_of_the_question_or_none() {
    let asked_about = || item("l1", "Einkauf", "Hafermilch");
    for (then, left) in [
        (vec![asked_about(), item("l2", "Einkauf", "Milch")], vec!["l2"]),
        (vec![item("l2", "Einkauf", "Milch")], vec!["l2"]),
        (vec![item("l1", "Einkauf", "Hafermilch 2 Liter")], vec!["l1"]),
        // on another list now, or ticked off
        (vec![item("l1", "Drogerie", "Hafermilch")], vec!["l1"]),
        (vec![ticked(asked_about())], vec!["l1"]),
    ] {
        let (core, fake, _) = call("list_remove", json!({"item": "milch"}), &[asked_about()]);
        keep(&fake, &then);
        yes(&core);
        assert_eq!(ids(&fake), left, "{then:?}");
        if left.len() == then.len() {
            assert_eq!(told(&fake)["error"], "not_found", "{then:?}");
        }
    }
}

#[test]
fn when_no_entry_or_several_fit_the_model_gets_the_ones_there_are() {
    let entries = [item("l1", "Einkauf", "Milch"), item("l2", "Drogerie", "Milch"), item("l3", "Einkauf", "Brot"), item("l4", "Einkauf", "Brot")];
    let (core, fake, r) = call("list_remove", json!({"item": "Milch"}), &entries);
    let choices = json!([{"item": "Milch", "list": "Einkauf"}, {"item": "Milch", "list": "Drogerie"}]);
    tells(&core, &fake, &r, json!({"ok": false, "error": "ambiguous", "choices": choices}));
    let (_, _, r) = call("list_remove", choices[1].clone(), &entries);
    asks(&r, choices[1].clone());
    // twice the same on one list: one of them
    let (core, fake, r) = call("list_remove", json!({"item": "Brot"}), &entries);
    asks(&r, json!({"item": "Brot", "list": "Einkauf"}));
    yes(&core);
    assert_eq!(ids(&fake), ["l1", "l2", "l4"]);
    // not on this list, and no such list
    let (core, fake, r) = call("list_remove", json!({"item": "Brot", "list": "Drogerie"}), &entries);
    tells(&core, &fake, &r, json!({"ok": false, "error": "not_found", "items": [{"item": "Milch", "list": "Drogerie"}]}));
    let (core, fake, r) = call("list_remove", json!({"item": "Brot", "list": "Garten"}), &entries);
    tells(&core, &fake, &r, json!({"ok": false, "error": "not_found", "lists": [{"list": "Einkauf"}, {"list": "Drogerie"}]}));
}

#[test]
fn emptying_a_list_names_the_real_one_says_how_many_and_spares_a_later_entry() {
    let entries = [item("l1", "Einkaufsliste", "Milch"), ticked(item("l2", "Einkaufsliste", "Brot")), item("l3", "Baumarkt", "Schrauben")];
    for said in ["Einkaufsliste", "einkauf"] {
        let (core, fake, r) = call("list_clear", json!({"list": said}), &entries);
        // what is ticked off goes too, so it counts
        asks(&r, json!({"list": "Einkaufsliste", "count": 2}));
        fake.0.lock().unwrap().entries.push(item("l4", "Einkaufsliste", "Eier"));
        yes(&core);
        assert_eq!(ids(&fake), ["l3", "l4"], "{said}");
        assert_eq!(told(&fake), json!({"ok": true, "list": "Einkaufsliste", "deleted": 2, "left": 1}));
    }
    // an entry that is on another list now stays
    let (core, fake, _) = call("list_clear", json!({"list": "Einkaufsliste"}), &entries);
    keep(&fake, &[item("l1", "Baumarkt", "Milch"), entries[1].clone()]);
    yes(&core);
    assert_eq!((ids(&fake), &told(&fake)["deleted"]), (vec!["l1".to_string()], &json!(1)));
}

#[test]
fn nobody_is_asked_about_a_list_that_does_not_exist_or_could_be_two() {
    let entries = [item("l1", "Einkauf Rewe", "Milch"), item("l2", "Einkauf Netto", "Brot")];
    let lists = json!([{"list": "Einkauf Rewe"}, {"list": "Einkauf Netto"}]);
    let (core, fake, r) = call("list_clear", json!({"list": "Garten"}), &entries);
    tells(&core, &fake, &r, json!({"ok": false, "error": "not_found", "lists": lists}));
    let (core, fake, r) = call("list_clear", json!({"list": "Einkauf"}), &entries);
    tells(&core, &fake, &r, json!({"ok": false, "error": "ambiguous", "choices": lists}));
    let (_, _, r) = call("list_clear", lists[1].clone(), &entries);
    asks(&r, json!({"list": "Einkauf Netto", "count": 1}));
}
