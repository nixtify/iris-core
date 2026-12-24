//! The model's changes in the workspace belong to its request: they end with it, wait with it, and go back with it. The
//! notes skill is a stand-in that writes there. Invented examples.

mod common;

use common::*;
use iris_core::actions::Args;
use iris_core::{Cx, Reply, Skill};
use iris_ffi::{IrisCore, Workspace};
use iris_store::notes::{self, note};
use iris_store::tags::{self, Owner};
use iris_store::workspace::{Origin, State, Table};
use serde_json::{json, Value};
use std::sync::Arc;

/// `note.add` writes a note, `note.clear` deletes all of them after a yes.
struct Notes(Arc<Workspace>);

impl Skill for Notes {
    fn manifest(&self) -> &'static str {
        "id = \"notes\"\npriority = 1000"
    }

    fn language(&self, _code: &str) -> Option<&'static str> {
        Some("")
    }

    fn handle(&self, _intent: &str, _cx: &mut Cx) -> Option<Reply> {
        None
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        let step = cx.workspace_step().expect("a workspace is open");
        let done = self.0.store().try_edit(&step, |e| match action {
            "note.add" => note::create(e, None, args.text("text").unwrap_or_default(), "").map(drop),
            _ => notes::all(e)?.iter().try_for_each(|(n, _)| note::delete(e, &n.id)),
        });
        done.expect("the stand-in writes what fits");
        Some(Reply::done("Gut."))
    }
}

/// On a file, because the steps of one in memory end with every start. Linux keeps the file for as long as it is open.
fn file(now: i64) -> Arc<Workspace> {
    let dir = tempfile::tempdir().unwrap();
    Workspace::over(iris_store::Workspace::open(dir.path()).unwrap().with_clock(move || now))
}

fn room() -> (Arc<IrisCore>, Fake, Arc<Workspace>) {
    let (core, fake) = setup(Vec::new());
    let ws = file(NOW);
    core.add_skill(Box::new(Notes(ws.clone()))).unwrap();
    core.set_workspace(ws.clone());
    (core, fake, ws)
}

fn titles(ws: &Workspace) -> Vec<String> {
    let mut titles: Vec<String> = ws.store().try_read(notes::all).unwrap().into_iter().map(|(note, _)| note.title).collect();
    titles.sort();
    titles
}

fn write(text: &str) -> (&str, Value) {
    ("note_add", json!({"text": text}))
}

fn request(core: &IrisCore, fake: &Fake, made: &[(&str, Value)]) -> Value {
    fake.replies(vec![calls(made), text("Gut.")]);
    say(core, "Bitte", &[])
}

fn undo(core: &IrisCore, fake: &Fake) -> Value {
    request(core, fake, &[("entry_undo", json!({}))])["done"][0]["result"].clone()
}

fn open_steps(ws: &Workspace) -> usize {
    ws.store().open_steps().unwrap().len()
}

#[test]
fn a_turn_is_one_step_that_ends_with_it() {
    let (core, fake, ws) = room();
    fake.replies(vec![calls(&[write("Milch"), ("timer_set", json!({"seconds": 600, "label": "Tee"}))]), calls(&[write("Brot")]), text("Gut.")]);
    say(&core, "Milch, Tee und Brot", &[]);
    assert_eq!((titles(&ws).len(), open_steps(&ws)), (2, 0));
    assert_eq!(undo(&core, &fake)["undone"].as_array().unwrap().len(), 3);
    assert_eq!((titles(&ws).len(), fake.0.lock().unwrap().entries.len()), (0, 0));
}

#[test]
fn a_turn_that_waits_keeps_its_step_and_the_yes_belongs_to_it() {
    let (core, fake, ws) = room();
    fake.replies(vec![calls(&[write("Milch"), ("note_clear", json!({}))])]);
    assert_eq!(say(&core, "Milch, und leere die Notizen", &[])["kind"], "confirm");
    fake.replies(vec![text("Wale singen.")]);
    say(&core, "Erzähl mir etwas über Wale", &[]);
    assert_eq!(open_steps(&ws), 1, "a request in between does not end it");
    // somebody opens the file a second time, and hands it over
    core.set_workspace(ws.clone());
    fake.replies(vec![calls(&[write("Brot")]), text("Gut.")]);
    assert_eq!(yes(&core)["kind"], "answer");
    assert_eq!((titles(&ws), open_steps(&ws)), (vec!["Brot".to_string()], 0));
    undo(&core, &fake);
    assert_eq!(titles(&ws), [""; 0]);
    assert_eq!(undo(&core, &fake)["error"], "nothing_to_undo", "all of it was one step");
}

#[test]
fn a_yes_works_after_the_person_has_taken_the_step_back_on_the_screen() {
    let (core, fake, ws) = room();
    request(&core, &fake, &[write("Eier")]);
    fake.replies(vec![calls(&[write("Milch"), ("note_clear", json!({}))])]);
    assert_eq!(say(&core, "Milch, und leere die Notizen", &[])["kind"], "confirm");
    ws.undo(ws.store().open_steps().unwrap().remove(0).id);
    assert_eq!(titles(&ws), ["Eier"]);
    fake.replies(vec![calls(&[write("Brot")]), text("Gut.")]);
    assert_eq!(yes(&core)["kind"], "answer");
    assert_eq!((titles(&ws), open_steps(&ws)), (vec!["Brot".to_string()], 0));
    undo(&core, &fake);
    assert_eq!(titles(&ws), ["Eier"], "what followed the yes is one step");
}

#[test]
fn a_no_ends_the_step() {
    let (core, fake, ws) = room();
    fake.replies(vec![calls(&[write("Milch"), ("note_clear", json!({}))])]);
    let id = say(&core, "Milch, und leere die Notizen", &[])["id"].as_str().unwrap().to_string();
    fake.replies(vec![text("Gut, dann nicht.")]);
    core.agent_confirm(id, false, String::new());
    assert_eq!((titles(&ws).len(), open_steps(&ws)), (1, 0));
}

#[test]
fn a_model_that_fails_in_the_middle_leaves_a_step_to_take_back() {
    let (core, fake, ws) = room();
    fake.replies(vec![calls(&[write("Milch")])]);
    assert_eq!(say(&core, "Milch", &[])["kind"], "failed");
    assert_eq!((titles(&ws).len(), open_steps(&ws)), (1, 0));
    assert_eq!(undo(&core, &fake)["undone"][0]["title"], "Milch");
}

/// A step the last run of the app has written: a new note, and a tag with another name, which the person deletes.
fn before_the_restart(ws: &Workspace) -> String {
    let store = ws.store();
    let user = store.begin_step(Origin::User, None, "").unwrap();
    store.try_edit(&user, |e| tags::create(e, "laden", "")).unwrap();
    store.end_step(&user).unwrap();
    let step = store.begin_step(Origin::Agent, None, "").unwrap();
    store.try_edit(&step, |e| {
        note::create(e, None, "Milch", "")?;
        let tag = tags::find(e, "laden")?.unwrap();
        tags::rename(e, &tag.id, "Einkauf")
    }).unwrap();
    let user = store.begin_step(Origin::User, None, "").unwrap();
    store.try_edit(&user, |e| {
        let tag = tags::find(e, "Einkauf")?.unwrap();
        Ok(e.delete(Table::Tag, &tag.id)?)
    }).unwrap();
    store.end_step(&user).unwrap();
    step
}

fn restarted() -> (Arc<IrisCore>, Fake, Arc<Workspace>, String) {
    let ws = file(NOW - 1);
    let step = before_the_restart(&ws);
    let (core, fake) = setup(Vec::new());
    core.set_workspace(ws.clone());
    (core, fake, ws, step)
}

#[test]
fn a_step_from_before_the_restart_is_ended_and_goes_back_in_its_conversation() {
    let (core, fake, ws, step) = restarted();
    assert_eq!(ws.store().step(&step).unwrap().state, State::Kept);
    assert_eq!(undo(&core, &fake)["error"], "nothing_to_undo", "without a word the conversation began with the app");
    fake.replies(vec![calls(&[("entry_undo", json!({}))]), text("Gut.")]);
    let turn = say_with(&core, "Mach das rückgängig", &[], json!({"began_at": NOW - 60_000}));
    let result = &turn["done"][0]["result"];
    assert_eq!(result["undone"], json!([{"kind": "note", "title": "Milch", "was": "created"}]), "{turn}");
    assert_eq!(result["lost"], json!([{"kind": "tag", "title": "Einkauf"}]));
    assert_eq!(titles(&ws), [""; 0]);
}

#[test]
fn the_screen_can_take_back_a_step_of_the_agent() {
    let (core, fake, ws, step) = restarted();
    let undone: Value = serde_json::from_str(&ws.undo(step.clone())).unwrap();
    assert_eq!((&undone["changed"], &undone["lost"]), (&json!(true), &json!([{"kind": "tag", "title": "Einkauf"}])));
    fake.replies(vec![calls(&[("entry_undo", json!({}))]), text("Gut.")]);
    let turn = say_with(&core, "Mach das rückgängig", &[], json!({"began_at": 0}));
    assert_eq!(turn["done"][0]["result"]["error"], "nothing_to_undo", "not twice");
}

/// All the step did was to put on a tag that is deleted since.
#[test]
fn a_step_with_nothing_left_to_do_says_so_on_the_screen() {
    let (_, _, ws) = room();
    let store = ws.store();
    let step = store.begin_step(Origin::User, None, "").unwrap();
    let id = store.try_edit(&step, |e| note::create(e, None, "Milch", "")).unwrap();
    store.end_step(&step).unwrap();
    let step = store.begin_step(Origin::Agent, None, "").unwrap();
    let tag = store.try_edit(&step, |e| tags::add(e, Owner::Note, &id, "laden")).unwrap();
    store.end_step(&step).unwrap();
    let user = store.begin_step(Origin::User, None, "").unwrap();
    store.try_edit(&user, |e| tags::delete(e, &tag)).unwrap();
    let undone: Value = serde_json::from_str(&ws.undo(step)).unwrap();
    assert_eq!((&undone["ok"], &undone["changed"], &undone["undone"]), (&json!(true), &json!(false), &json!([])));
}

#[test]
fn what_the_app_did_itself_is_the_last_request() {
    let (core, fake, ws) = room();
    fake.replies(vec![calls(&[("note_add", json!({"text": "Milch"}))]), text("Gut.")]);
    say(&core, "Notiere Milch", &[]);
    assert!(core.acted_elsewhere("call.start".into(), json!({"contact": "Alex"}).to_string()));
    let known = ws.store().latest_step(Origin::Agent, 0, None).unwrap().unwrap();
    assert_eq!((known.state, &known.effects[0]["did"]), (State::Kept, &json!("call.start")), "at once, before the next request");
    let undo = || {
        fake.replies(vec![calls(&[("entry_undo", json!({}))]), text("Gut.")]);
        say(&core, "Rückgängig", &[])["done"][0]["result"].clone()
    };
    assert_eq!(undo(), json!({"ok": false, "error": "cannot_undo", "not_undone": [{"did": "call.start", "contact": "Alex"}]}));
    // arguments nobody can read do not make it undone
    assert!(!core.acted_elsewhere("app.open".into(), "[".into()));
    assert_eq!(undo()["not_undone"], json!([{"did": "app.open"}]));
    assert_eq!(titles(&ws), ["Milch"]);
    assert!(ws.store().open_steps().unwrap().is_empty());
}

#[test]
fn without_the_model_undo_reaches_back_to_the_beginning_of_the_conversation_too() {
    // the app was started again since: only the workspace still knows the step
    let restarted = |began: Option<i64>| {
        let (core, fake, ws) = room();
        request(&core, &fake, &[write("Milch")]);
        let (after, _) = setup(Vec::new());
        after.set_workspace(ws.clone());
        if let Some(at) = began {
            after.conversation_began(at);
        }
        after.process("rückgängig".into(), "de".into());
        titles(&ws)
    };
    assert_eq!(restarted(Some(NOW - 1)), [""; 0]);
    assert_eq!(restarted(Some(NOW + 1)), ["Milch"], "a conversation that began later does not mean it");
}
