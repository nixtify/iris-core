//! Where a draft meets the rest of a turn: a call that is refused, "undo", a stop on the way, a word said in between.
//! In each of them nothing is in the workspace that nobody agreed to, and what the app is told is what happened.
//! Invented examples.

mod common;

use common::studio::*;
use common::*;
use iris_ffi::{IrisCore, Workspace};
use iris_store::lists::{item, list, section, Content, Sort as ListSort, Target};
use iris_store::workspace::DraftState;
use serde_json::{json, Value};

fn made(title: &str) -> (&'static str, Value) {
    ("note_create", json!({"title": title, "folder": "Neu"}))
}

fn of<'a>(done: &'a Value, id: &str) -> Vec<&'a Value> {
    done.as_array().unwrap().iter().filter(|d| d["id"] == id).collect()
}

#[test]
fn a_call_that_is_refused_begins_no_draft() {
    let refused = [
        ("note_delete", json!({"id": "n999"})),
        ("note_rewrite", json!({"id": "n999", "text": "Neu"})),
        ("note_merge", json!({"ids": ["n999"], "into": "n998"})),
        ("note_delete_folder", json!({"folder": "Gibtsnicht"})),
        ("list_delete", json!({"list": "Gibtsnicht"})),
        ("list_delete_items", json!({"list": "Gibtsnicht"})),
    ];
    for call in refused {
        let s = studio();
        s.fake.replies(vec![calls(&[made("Milch")]), calls(std::slice::from_ref(&call)), text("Notiert.")]);
        let r = say(&s.core, "Notier Milch und lösch das andere", &[]);
        assert_eq!((&r["open"], s.state(), r.get("abandoned")), (&json!([]), None, None), "{call:?}: {r}");
        assert_eq!((s.notes_in("Neu"), of(&r["done"], "note.create")[0]["result"].get("preview")), (vec!["Milch".to_string()], None), "{call:?}");
        assert_eq!(s.undo()["undone"][0]["title"], "Milch", "{call:?}");
        assert_eq!(s.notes_in("Neu").len(), 0);
    }
}

#[test]
fn what_is_done_says_what_happened_to_the_draft_and_beside_it() {
    let s = studio();
    let r = s.deleted("E");
    assert_eq!(r["open"][0]["risk"], "delete");
    assert_eq!(yes(&s.core)["done"][0]["risk"], "delete", "a yes on the screen");
    s.deleted("F");
    let r = s.answered("Ja, 1 Notiz löschen", "yes", vec![text("Fertig.")]);
    assert_eq!(of(&r["done"], "entry.draft")[0]["risk"], "delete", "a yes in words: {r}");

    let s = studio();
    let id = s.rebuilt()["open"][0]["id"].clone();
    s.fake.replies(vec![calls(&[made("Milch"), ("confirm_decide", json!({"id": id, "decision": "change"}))]), s.moves(&["E"]), text("So?")]);
    let r = say(&s.core, "Notier Milch, und nimm E auch mit", &[]);
    assert_eq!(of(&r["done"], "note.create")[0]["result"].get("preview"), None, "it is in the notes: {r}");
    assert_eq!((s.notes_in("Neu"), &r["open"][0]["args"]["done"]), (vec!["Milch".to_string()], &json!(["note.create"])), "{r}");
    assert_eq!(r["replies"].as_array().unwrap().len(), 1, "and has its card: {r}");
    answer(&s.core, false);
    assert_eq!(s.notes_in("Neu"), ["Milch"]);
}

#[test]
fn a_turn_that_fails_lists_nothing_that_was_only_in_the_draft() {
    let s = studio();
    s.fake.replies(vec![s.moves(&["A"]), calls(&[("entry_draft", json!({}))]), s.moves(&["B"])]);
    let r = say(&s.core, "Räum auf", &[]);
    assert_eq!((&r["kind"], of(&r["done"], "note.move").len()), (&json!("failed"), 1), "{r}");
}

#[test]
fn undo_waits_until_the_draft_is_decided() {
    let s = studio();
    s.fake.replies(vec![calls(&[made("Milch")]), text("Notiert.")]);
    say(&s.core, "Notier Milch", &[]);
    s.fake.replies(vec![calls(&[("entry_draft", json!({}))]), calls(&[("entry_undo", json!({}))]), s.moves(&["A"]), text("So?")]);
    let r = say(&s.core, "Räum auf und nimm das Letzte zurück", &[]);
    assert_eq!(of(&r["done"], "entry.undo").len(), 0, "{r}");
    assert_eq!(s.notes_in("Neu"), ["Milch"]);
    let r = yes(&s.core);
    assert_eq!(r["done"][0]["result"], json!({"ok": true, "draft": "kept"}), "nothing is in the way: {r}");
}

#[test]
fn a_draft_stays_as_shown_when_the_model_only_asks_for_it_again() {
    let s = studio();
    s.rebuilt();
    let r = s.answered("Mach es anders", "change", vec![calls(&[("entry_draft", json!({}))])]);
    assert_eq!((&r["kind"], r.get("abandoned"), s.state()), (&json!("failed"), None, Some(DraftState::Previewing)), "{r}");
    assert_eq!(r["open"][0]["spoken"], "4 Notizen verschoben");
}

#[test]
fn a_tick_before_the_model_is_there_leaves_the_question_open() {
    let s = studio();
    s.rebuilt();
    let core = IrisCore::new(Box::new(s.fake.clone()));
    let ws = Workspace::over(iris_store::Workspace::open(s.dir.path()).unwrap().with_clock(|| NOW));
    core.set_workspace(ws);
    core.show_drafts("de".into());
    assert_eq!(yes(&core)["kind"], "failed");
    assert_eq!(open(&core)[0].get("confirmed"), None, "it can still be answered");
    core.set_http(Box::new(s.fake.clone()));
    assert_eq!(yes(&core)["done"][0]["result"]["draft"], "kept");
}

#[test]
fn emptying_a_note_is_a_deletion() {
    let s = studio();
    let id = s.id("A");
    s.fake.replies(vec![calls(&[("note_rewrite", json!({"id": id, "text": ""}))]), text("Soll ich?")]);
    let q = say(&s.core, "Mach A leer", &[])["open"][0].clone();
    assert_eq!((&q["risk"], &q["args"]["loses_text"]), (&json!("delete"), &json!(["A"])), "{q}");
}

#[test]
fn what_was_said_into_a_draft_that_is_given_up_comes_back() {
    let s = studio();
    let core = s.core.clone();
    s.fake.on_call(move |_, _| {
        core.agent_interject("t1".into(), "Und B auch".into());
        json!({"ok": true})
    });
    s.fake.replies(vec![calls(&[("entry_draft", json!({}))]), calls(&[("app_open", json!({"app": "Karten"}))]), s.moves(&["B"])]);
    let r = say_with(&s.core, "Räum auf", &[], json!({"turn": "t1"}));
    assert_eq!((&r["kind"], &r["unheard"]), (&json!("failed"), &json!(["Und B auch"])), "{r}");
}

#[test]
fn a_no_while_another_request_runs_does_not_bring_the_question_back() {
    let s = studio();
    let id = s.rebuilt()["open"][0]["id"].as_str().unwrap().to_string();
    let core = s.core.clone();
    let no = std::sync::Arc::new(std::sync::Mutex::new(None));
    let tapped = no.clone();
    s.fake.on_call(move |_, _| {
        let (core, id) = (core.clone(), id.clone());
        let tap = core.clone();
        *tapped.lock().unwrap() = Some(std::thread::spawn(move || tap.agent_confirm(id, false, "t2".into())));
        // the tap has taken the question off and now waits for this turn
        while core.agent_open() != "[]" {
            std::thread::yield_now();
        }
        json!({"ok": true})
    });
    s.fake.replies(vec![calls(&[("app_open", json!({"app": "Karten"}))]), text("Offen.")]);
    let r = say(&s.core, "Öffne Karten", &[]);
    no.lock().unwrap().take().unwrap().join().unwrap();
    assert_eq!((&r["open"], s.state()), (&json!([]), None), "{r}");
}

#[test]
fn what_goes_from_the_lists_goes_into_the_draft_too() {
    let s = studio();
    s.by_hand(|e| {
        for (name, titles) in [("Einkauf", &["Milch", "Brot"][..]), ("Urlaub", &["Zelt"][..])] {
            let id = list::create(e, name, "", ListSort::default())?;
            section::create(e, &id, "Später")?;
            titles.iter().try_for_each(|title| item::create(e, Target::AboveSections(&id), &Content { title: title.to_string(), ..Content::default() }).map(drop))?;
        }
        Ok(())
    });
    let before = items(&s.ws);
    s.fake.replies(vec![
        calls(&[("list_delete_items", json!({"list": "Einkauf"})), ("list_delete_section", json!({"list": "Einkauf", "section": "Später"})), ("list_delete", json!({"list": "Urlaub"}))]),
        text("Soll ich?"),
    ]);
    let r = say(&s.core, "Räum die Listen auf", &[]);
    assert_eq!(items(&s.ws), before, "nothing is gone before the yes: {r}");
    let asked = open(&s.core);
    assert_eq!((asked.len(), &r["open"][0]["risk"]), (1, &json!("delete")), "{r}");
    assert_eq!(s.state(), Some(DraftState::Previewing), "{r}");
    yes(&s.core);
    assert_eq!((items(&s.ws), s.state()), (Vec::new(), None));
}

#[test]
fn deleting_no_items_is_not_worth_a_draft() {
    let s = studio();
    s.by_hand(|e| list::create(e, "Einkauf", "", ListSort::default()).map(drop));
    s.fake.replies(vec![calls(&[("list_delete_items", json!({"list": "Einkauf"}))]), text("Da ist nichts.")]);
    let r = say(&s.core, "Leer die Einkaufsliste", &[]);
    assert_eq!((&r["open"], s.state(), &r["done"][0]["result"]["deleted"]), (&json!([]), None, &json!(0)), "{r}");
}

#[test]
fn an_item_the_person_wiped_away_themselves_does_not_block_the_yes() {
    let s = studio();
    s.by_hand(|e| {
        let id = list::create(e, "Einkauf", "", ListSort::default())?;
        ["Milch", "Brot"].iter().try_for_each(|title| item::create(e, Target::AboveSections(&id), &Content { title: title.to_string(), ..Content::default() }).map(drop))
    });
    s.fake.replies(vec![calls(&[("list_delete_items", json!({"list": "Einkauf"}))]), text("Soll ich?")]);
    say(&s.core, "Leer die Einkaufsliste", &[]);
    let (milk, _) = item_id(&s.ws, "Milch");
    s.by_hand(|e| item::delete(e, &[milk.as_str()], true).map(drop));
    let r = yes(&s.core);
    assert_eq!((&r["done"][0]["result"]["ok"], open(&s.core).len(), items(&s.ws)), (&json!(true), 0, Vec::new()), "{r}");
}

#[test]
fn undo_after_a_yes_with_nothing_left_leaves_what_came_before() {
    let s = studio();
    s.by_hand(|e| {
        let id = list::create(e, "Einkauf", "", ListSort::default())?;
        item::create(e, Target::AboveSections(&id), &Content { title: "Milch".into(), ..Content::default() }).map(drop)
    });
    s.fake.replies(vec![calls(&[made("Geschenkidee")]), text("Notiert.")]);
    say(&s.core, "Notier eine Geschenkidee", &[]);
    s.fake.replies(vec![calls(&[("list_delete_items", json!({"list": "Einkauf"}))]), text("Soll ich?")]);
    say(&s.core, "Leer die Einkaufsliste", &[]);
    let (milk, _) = item_id(&s.ws, "Milch");
    s.by_hand(|e| item::delete(e, &[milk.as_str()], true).map(drop));
    yes(&s.core);
    let undone = s.undo();
    assert_eq!((&undone["changed"], &undone["undone"], s.notes_in("Neu")), (&json!(false), &json!([]), vec!["Geschenkidee".to_string()]), "{undone}");
}
