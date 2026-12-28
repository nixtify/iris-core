//! "Undo" takes back what one request changed, all of it, also when the request waited for the user's yes. Invented
//! examples.

mod common;

use common::*;
use iris_ffi::{IrisCore, Workspace};
use serde_json::{json, Value};
use std::sync::Arc;

const UNDO: &str = "Mach das rückgängig";

fn timer(label: &str) -> (&str, Value) {
    ("timer_set", json!({"seconds": 600, "label": label}))
}

fn item(item: &str) -> (&'static str, Value) {
    ("list_add", json!({"list": "Einkauf", "items": [{"title": item}]}))
}

/// The core with an empty list for shopping and one for ideas.
fn room(every_capability: bool) -> (Arc<IrisCore>, Fake, Arc<Workspace>) {
    let (core, fake) = setup_with(Vec::new(), every_capability);
    let ws = with_lists(&core, &[("Einkauf", &[]), ("Ideen", &[])]);
    (core, fake, ws)
}

/// The timers and what is on the lists.
fn titles(fake: &Fake, ws: &Workspace) -> Vec<String> {
    let mut titles: Vec<String> = fake.0.lock().unwrap().entries.iter().map(|e| e["title"].as_str().unwrap().to_string()).collect();
    titles.extend(items(ws).into_iter().map(|(_, _, title)| title));
    titles.sort();
    titles
}

/// One request: the model makes `made`, then answers.
fn request(core: &IrisCore, fake: &Fake, made: &[(&str, Value)]) -> Value {
    fake.replies(vec![calls(made), text("Gut.")]);
    say(core, "Bitte", &[])
}

/// "Take that back" as a request of its own; what the tool said.
fn undo(core: &IrisCore, fake: &Fake) -> Value {
    fake.replies(vec![calls(&[("entry_undo", json!({}))]), text("Gut.")]);
    say(core, UNDO, &[])["done"][0]["result"].clone()
}

fn undone(core: &IrisCore, fake: &Fake) -> Vec<String> {
    let result = undo(core, fake);
    let mut titles: Vec<String> = result["undone"].as_array().unwrap_or_else(|| panic!("{result}")).iter().map(|e| e["title"].as_str().unwrap().to_string()).collect();
    titles.sort();
    titles
}

/// An idea is there. The user asks for a timer and for the list of ideas to be emptied: the timer is set, the rest waits.
fn waiting() -> (Arc<IrisCore>, Fake, Arc<Workspace>, Value) {
    let (core, fake, ws) = room(false);
    request(&core, &fake, &[("list_add", json!({"list": "Ideen", "items": [{"title": "Idee"}]}))]);
    fake.replies(vec![calls(&[timer("Tee"), ("list_delete_items", json!({"list": "Ideen"}))])]);
    let asked = say(&core, "Stell einen Teetimer und leere die Ideen", &[]);
    assert_eq!((&asked["kind"], &asked["action"]), (&json!("confirm"), &json!("list.delete_items")), "{asked}");
    assert_eq!(titles(&fake, &ws), ["Idee", "Tee"]);
    (core, fake, ws, asked["id"].clone())
}

#[test]
fn every_change_of_a_turn_goes_back_also_from_different_replies() {
    let (core, fake, ws) = room(false);
    request(&core, &fake, &[item("Brot")]);
    fake.replies(vec![calls(&[timer("Tee"), item("Milch")]), calls(&[item("Käse")]), text("Gut.")]);
    say(&core, "Teetimer, Milch und Käse", &[]);
    assert_eq!(titles(&fake, &ws), ["Brot", "Käse", "Milch", "Tee"]);
    assert_eq!(undone(&core, &fake), ["Käse", "Milch", "Tee"]);
    assert_eq!(undone(&core, &fake), ["Brot"]);
    assert_eq!(undo(&core, &fake)["error"], "nothing_to_undo");
}

#[test]
fn without_a_model_the_same_step_goes_back() {
    let (core, fake, ws) = room(false);
    request(&core, &fake, &[timer("Tee"), item("Milch")]);
    core.process(UNDO.into(), "de".into());
    assert_eq!(titles(&fake, &ws), [""; 0]);
}

#[test]
fn a_tick_lands_in_the_step_of_the_request_that_asked() {
    let (core, fake, ws, _) = waiting();
    // the turn goes on after the yes: that belongs to it as well
    fake.replies(vec![calls(&[item("Milch")]), text("Gut.")]);
    assert_eq!(yes(&core)["kind"], "answer");
    assert_eq!(titles(&fake, &ws), ["Milch", "Tee"]);
    assert_eq!(undone(&core, &fake), ["Idee", "Milch", "Tee"]);
    assert_eq!(titles(&fake, &ws), ["Idee"]);
}

#[test]
fn a_spoken_yes_lands_there_too_and_what_else_the_user_asks_for_does_not() {
    let (core, fake, ws, id) = waiting();
    let mut made = agrees(&id, "list_delete_items");
    let more = calls(&[item("Milch"), item("Milch")])["choices"][0]["message"]["tool_calls"][1].clone();
    made["choices"][0]["message"]["tool_calls"].as_array_mut().unwrap().push(more);
    fake.replies(vec![made, text("Gut.")]);
    let r = say(&core, "Ja, alle löschen, und setz Milch auf die Liste", &[]);
    assert_eq!(r["done"].as_array().map(Vec::len), Some(2), "{r}");
    assert_eq!(titles(&fake, &ws), ["Milch", "Tee"]);
    assert_eq!(undone(&core, &fake), ["Milch"]);
    assert_eq!(undone(&core, &fake), ["Idee", "Tee"]);
    assert_eq!(titles(&fake, &ws), ["Idee"]);
}

#[test]
fn after_a_change_of_another_request_the_yes_begins_a_new_step() {
    // the other request came from the model, or from the phone without one
    for model in [true, false] {
        let (core, fake, ws, _) = waiting();
        if model {
            request(&core, &fake, &[item("Milch")]);
        } else {
            core.process("Setz Milch auf die Einkaufsliste".into(), "de".into());
        }
        fake.replies(vec![text("Gut.")]);
        assert_eq!(yes(&core)["kind"], "answer");
        assert_eq!(titles(&fake, &ws), ["Milch", "Tee"], "{model}");
        assert_eq!(undone(&core, &fake), ["Idee"], "{model}");
        assert_eq!(undone(&core, &fake), ["Milch"], "{model}");
        assert_eq!(undone(&core, &fake), ["Tee"], "{model}");
    }
}

#[test]
fn a_request_in_between_that_only_talks_changes_nothing_about_that() {
    let (core, fake, _, _) = waiting();
    fake.replies(vec![text("Wale singen.")]);
    say(&core, "Erzähl mir etwas über Wale", &[]);
    fake.replies(vec![text("Gut.")]);
    assert_eq!(yes(&core)["kind"], "answer");
    assert_eq!(undone(&core, &fake), ["Idee", "Tee"]);
}

#[test]
fn a_request_that_waits_can_be_taken_back_and_a_later_yes_begins_a_new_step() {
    let (core, fake, ws, _) = waiting();
    assert_eq!(undone(&core, &fake), ["Tee"]);
    assert_eq!(open(&core).len(), 1, "the question is still there");
    fake.replies(vec![text("Gut.")]);
    assert_eq!(yes(&core)["kind"], "answer");
    assert_eq!(titles(&fake, &ws), [""; 0]);
    assert_eq!(undone(&core, &fake), ["Idee"]);
}

#[test]
fn a_question_asked_once_more_keeps_its_step() {
    let (core, fake, _ws, id) = waiting();
    // a yes that does not name what is deleted is no yes: the same question once more, now from the second turn
    fake.replies(vec![calls(&[("confirm_decide", json!({"id": id, "decision": "yes"}))])]);
    let again = say(&core, "Ja", &[]);
    assert_eq!((&again["kind"], &again["id"]), (&json!("confirm"), &id), "{again}");
    fake.replies(vec![text("Gut.")]);
    assert_eq!(yes(&core)["kind"], "answer");
    assert_eq!(undone(&core, &fake), ["Idee", "Tee"]);
}

#[test]
fn after_a_no_what_the_model_still_does_belongs_to_the_request() {
    let (core, fake, ws, _) = waiting();
    fake.replies(vec![calls(&[item("Milch")]), text("Gut.")]);
    assert_eq!(answer(&core, false)["kind"], "answer");
    assert_eq!(undone(&core, &fake), ["Milch", "Tee"]);
    assert_eq!(titles(&fake, &ws), ["Idee"]);
}

#[test]
fn a_turn_that_writes_and_takes_back_means_the_request_before() {
    let (core, fake, ws) = room(false);
    request(&core, &fake, &[item("Brot")]);
    request(&core, &fake, &[item("Milch"), ("entry_undo", json!({})), item("Käse")]);
    assert_eq!(titles(&fake, &ws), ["Käse", "Milch"]);
    let r = request(&core, &fake, &[timer("Tee"), ("entry_undo", json!({})), ("entry_undo", json!({}))]);
    assert_eq!(r["done"][2]["result"]["error"], "nothing_to_undo", "{r}");
    assert_eq!(titles(&fake, &ws), ["Tee"]);
}

#[test]
fn a_call_stays_the_last_request_also_after_its_yes() {
    // (together with an entry in one request)
    for together in [false, true] {
        let (core, fake, ws) = room(true);
        let call = ("call_start", json!({"contact": "Alex"}));
        let made = if together { vec![item("Milch"), call] } else { vec![call] };
        if !together {
            request(&core, &fake, &[item("Milch")]);
        }
        fake.replies(vec![calls(&made), text("Gut.")]);
        assert_eq!(say(&core, "Bitte", &[])["kind"], "confirm");
        assert_eq!(yes(&core)["kind"], "answer");
        let result = undo(&core, &fake);
        let stays = json!([{"did": "call.start", "contact": "Alex"}]);
        assert_eq!(result["not_undone"], stays, "{result}");
        if together {
            assert_eq!((&result["ok"], &result["undone"][0]["title"]), (&json!(true), &json!("Milch")));
            assert_eq!(titles(&fake, &ws), [""; 0]);
        } else {
            assert_eq!(result, json!({"ok": false, "error": "cannot_undo", "not_undone": stays}));
            assert_eq!(titles(&fake, &ws), ["Milch"]);
        }
    }
}

#[test]
fn what_the_phone_refused_or_only_looked_up_is_not_the_last_change() {
    let (core, fake, _) = room(true);
    request(&core, &fake, &[item("Milch")]);
    request(&core, &fake, &[("lyrics_show", json!({"song": "Yesterday"}))]);
    // also when the user had to agree to the service first
    fake.on_prepare(|action, _| if action == "lyrics.show" { json!({"ask": true}) } else { json!({}) });
    assert_eq!(request(&core, &fake, &[("lyrics_show", json!({"song": "Yesterday"}))])["kind"], "confirm");
    assert_eq!(yes(&core)["done"][0]["result"]["ok"], true);
    fake.on_call(|_, _| json!({"ok": false, "error": "not_found"}));
    request(&core, &fake, &[("app_open", json!({"app": "Musik"}))]);
    assert_eq!(undone(&core, &fake), ["Milch"]);
}

#[test]
fn a_call_after_a_spoken_yes_belongs_to_the_request_that_asked() {
    let (core, fake, _) = room(true);
    fake.replies(vec![calls(&[item("Milch"), ("call_start", json!({"contact": "Alex"}))])]);
    let asked = say(&core, "Setz Milch auf die Liste und ruf Alex an", &[]);
    fake.replies(vec![agrees(&asked["id"], "call_start"), text("Gut.")]);
    let r = say(&core, "Ja, ruf Alex an", &[]);
    assert_eq!(r["done"][0]["result"]["ok"], true, "{r}");
    let result = undo(&core, &fake);
    assert_eq!((&result["undone"][0]["title"], &result["not_undone"][0]["did"]), (&json!("Milch"), &json!("call.start")), "{result}");
}

#[test]
fn what_the_phone_may_have_done_is_the_last_change() {
    // it took too long or broke off, or the answer cannot be read
    for answer in [json!({"ok": false, "error": "failed"}), json!("?"), json!({})] {
        let (core, fake, ws) = room(true);
        request(&core, &fake, &[item("Milch")]);
        let said = answer.clone();
        fake.on_call(move |_, _| said.clone());
        // a lookup never counts
        request(&core, &fake, &[("lyrics_show", json!({"song": "Yesterday"})), ("app_open", json!({"app": "Musik"}))]);
        let result = undo(&core, &fake);
        assert_eq!(result, json!({"ok": false, "error": "cannot_undo", "not_undone": [{"did": "app.open", "app": "Musik"}]}), "{answer}");
        assert_eq!(titles(&fake, &ws), ["Milch"]);
    }
}
