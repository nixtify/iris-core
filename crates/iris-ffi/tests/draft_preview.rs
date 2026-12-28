//! What the screen reads of a waiting draft: the rows and their counts, and the text of one row. Invented examples.

mod common;

use common::studio::*;
use common::*;
use iris_ffi::{Workspace, WorkspaceListener};
use iris_store::notes::note;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<Vec<String>>>>);

impl WorkspaceListener for Heard {
    fn changed(&self, tables: Vec<String>) {
        self.0.lock().unwrap().push(tables);
    }
}

fn query(s: &Studio, request: Value) -> Value {
    serde_json::from_str(&s.ws.query(request.to_string())).unwrap()
}

/// The id of the waiting draft, as its question names it.
fn asked(s: &Studio) -> String {
    open(&s.core)[0]["draft"]["id"].as_str().unwrap().to_string()
}

fn row<'a>(diff: &'a Value, title: &str) -> &'a Value {
    diff["rows"].as_array().unwrap().iter().find(|row| row["title"] == title).unwrap_or_else(|| panic!("no row {title}: {diff}"))
}

#[test]
fn the_screen_gets_every_row_once() {
    let s = studio();
    s.fake.replies(vec![
        calls(&[
            ("note_move", json!({"id": s.id("A"), "folder": "Neu"})),
            ("note_rewrite", json!({"id": s.id("B"), "text": "Das ist B.\nUnd mehr."})),
            ("note_move", json!({"id": s.id("B"), "folder": "Neu"})),
            ("note_delete", json!({"id": s.id("C")})),
            ("note_create", json!({"title": "G", "folder": "Neu"})),
            ("note_merge", json!({"ids": [s.id("D")], "into": s.id("E")})),
        ]),
        text("Passt das?"),
    ]);
    say(&s.core, "Räum auf", &[]);
    let diff = query(&s, json!({"get": "draft", "draft": asked(&s)}));
    assert_eq!((&diff["ok"], &diff["revision"], &diff["done"]), (&json!(true), &open(&s.core)[0]["draft"]["revision"], &json!([])), "{diff}");
    let counts = json!({"added": 1, "removed": 1, "merged": 1, "changed": 2, "moved": 2, "unchanged": 1});
    assert_eq!(diff["counts"]["note"], counts, "{diff}");
    assert_eq!((&row(&diff, "A")["kinds"], &row(&diff, "A")["from"], &row(&diff, "A")["path"]), (&json!(["moved"]), &json!(["Alt"]), &json!(["Neu"])));
    assert_eq!((&row(&diff, "B")["kinds"], &row(&diff, "B")["text"]), (&json!(["moved", "changed"]), &json!(1)), "{diff}");
    assert_eq!((&row(&diff, "C")["kinds"], &row(&diff, "D")["kinds"], &row(&diff, "D")["into"]["title"]), (&json!(["removed"]), &json!(["merged"]), &json!("E")));
    assert_eq!((&row(&diff, "G")["kinds"], diff["rows"].as_array().unwrap().iter().filter(|r| r["title"] == "B").count()), (&json!(["added"]), 1));
}

#[test]
fn the_text_of_a_row_comes_when_it_is_asked_for() {
    let s = studio();
    s.by_hand(|e| note::append(e, &iris_store::notes::all(e)?.into_iter().find(|(n, _)| n.title == "A").unwrap().0.id, "Zwei Eier."));
    s.fake.replies(vec![calls(&[("note_rewrite", json!({"id": s.id("A"), "text": "Das ist A.\nDrei Eier."}))]), text("So?")]);
    say(&s.core, "Mach das schöner", &[]);
    let draft = asked(&s);
    let id = query(&s, json!({"get": "draft", "draft": draft}))["rows"][0]["id"].clone();
    let text = query(&s, json!({"get": "draft_text", "draft": draft, "object": "note", "id": id}));
    let lines = text["places"][0]["lines"].as_array().unwrap_or_else(|| panic!("{text}"));
    let side = |side: &str| lines.iter().filter(|line| line["side"] == side).map(|line| line["pieces"].as_array().unwrap().iter().map(|p| p["text"].as_str().unwrap()).collect::<String>()).collect::<Vec<_>>();
    assert_eq!((side("old").concat().contains("Zwei Eier."), side("new").concat().contains("Drei Eier.")), (true, true), "{text}");

    assert_eq!(query(&s, json!({"get": "draft_text", "draft": draft, "object": "folder", "id": id}))["error"], "protocol");
    assert_eq!(query(&s, json!({"get": "draft_text", "draft": draft, "object": "note", "id": "gibtsnicht"}))["error"], "not_found");
}

#[test]
fn a_draft_that_is_decided_is_gone_for_the_screen() {
    let s = studio();
    s.rebuilt();
    let draft = asked(&s);
    answer(&s.core, false);
    assert_eq!(query(&s, json!({"get": "draft", "draft": draft}))["error"], "draft_gone");
}

#[test]
fn the_screen_hears_of_a_rebuild_and_takes_exactly_that_one_back() {
    let dir = tempfile::tempdir().unwrap();
    let (core, fake) = setup_with(Vec::new(), true);
    let heard = Heard::default();
    let ws = Workspace::open(dir.path().to_str().unwrap().into(), Box::new(heard.clone())).unwrap();
    core.set_workspace(ws.clone());
    core.show_drafts("de".into());
    let s = Studio { core, fake, ws, dir };
    s.by_hand(|e| {
        let old = iris_store::notes::folder::create(e, None, "Alt", Default::default())?;
        iris_store::notes::folder::create(e, None, "Neu", Default::default())?;
        ["A", "B", "C", "D"].iter().try_for_each(|title| note::create(e, Some(&old), title, "").map(drop))
    });
    let state = |s: &Studio| query(s, json!({"get": "about"}))["draft"].clone();
    let drafts = |heard: &Heard| heard.0.lock().unwrap().iter().filter(|tables| **tables == ["draft"]).count();
    assert_eq!((state(&s), drafts(&heard)), (json!(null), 0));

    s.rebuilt();
    let step = open(&s.core)[0]["draft"]["step"].as_str().unwrap().to_string();
    // once when it began and once when it was ready to be shown
    assert_eq!((state(&s), drafts(&heard)), (json!("waiting"), 2));
    yes(&s.core);
    assert_eq!((state(&s), drafts(&heard), s.notes_in("Neu").len()), (json!(null), 3, 4));

    // a change of the person after it does not stand in the way of taking exactly the rebuild back
    s.by_hand(|e| note::create(e, None, "Später", "").map(drop));
    let undone: Value = serde_json::from_str(&s.ws.undo(step)).unwrap();
    assert_eq!((&undone["ok"], &undone["changed"], s.notes_in("Neu").len(), s.notes_in("Alt").len()), (&json!(true), &json!(true), 0, 4), "{undone}");
}
