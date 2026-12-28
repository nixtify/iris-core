//! What a request writes in the workspace is a part of its step for "undo", like its timers and settings.

mod workspace_room;

use iris_cli::Session;
use iris_core::steps::{Refused, StepStore, TakenBack};
use iris_core::actions::Args;
use iris_core::{Cx, Host, Reply, Skill};
use iris_store::notes::{self, note};
use iris_store::workspace::{Origin, State};
use iris_store::Workspace;
use jiff::Zoned;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use workspace_room::*;

#[test]
fn notes_and_timers_of_a_request_go_back_together() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Brot");
    r.s.engine.settle(&[]);
    let second = r.step();
    r.note(second, "Milch");
    r.timer(second, "Tee");
    r.note(second, "Eier");
    r.s.engine.settle(&[]);
    let undone = r.undo();
    assert_eq!(names(&undone), [("timer", "Tee", "created"), ("note", "Eier", "created"), ("note", "Milch", "created")]);
    assert!(undone.get("not_undone").is_none(), "{undone}");
    assert_eq!((r.notes(), r.timers()), (vec!["Brot".to_string()], Vec::new()));
    assert!(r.s.host.0.lock().unwrap().scheduled.is_empty());
    assert_eq!(names(&r.undo()), [("note", "Brot", "created")]);
    assert_eq!(r.undo()["error"], "nothing_to_undo");
}

#[test]
fn a_step_that_may_not_go_back_in_the_workspace_leaves_everything() {
    let mut r = room();
    let step = r.step();
    r.note(step, "Milch");
    r.timer(step, "Tee");
    r.s.engine.settle(&[]);
    r.by_hand(|e| {
        let id = notes::all(e)?.remove(0).0.id;
        note::set_text(e, &id, "von Hand")
    });
    let refused = r.undo();
    assert_eq!(refused, json!({"ok": false, "error": "changed_since", "rows": [{"kind": "note", "title": "Milch", "reason": "changed"}]}));
    assert_eq!((r.notes(), r.timers()), (vec!["Milch".to_string()], vec!["Tee".to_string()]));
}

#[test]
fn a_request_can_ask_for_an_undo_after_it_has_written_itself() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Brot");
    let step = r.step();
    r.note(step, "Milch");
    assert_eq!(names(&r.act(step, "entry.undo", json!({}))), [("note", "Brot", "created")]);
    r.note(step, "Eier");
    assert_eq!(r.act(step, "entry.undo", json!({}))["error"], "nothing_to_undo", "only its own is left");
    r.s.engine.settle(&[]);
    assert_eq!(r.notes(), ["Eier", "Milch"]);
}

#[test]
fn a_step_that_waits_for_the_user_stays_open_and_the_others_end() {
    let mut r = room();
    let (waits, done) = (r.step(), r.step());
    r.note(waits, "Milch");
    r.s.engine.settle(&[waits]);
    r.note(done, "Brot");
    r.s.engine.settle(&[waits]);
    let states: Vec<_> = r.ws.open_steps().unwrap();
    assert_eq!(states.len(), 1);
    r.s.engine.settle(&[]);
    assert!(r.ws.open_steps().unwrap().is_empty());
    let new = r.step();
    assert_eq!((r.s.engine.go_on(waits, new), r.s.engine.go_on(done, new)), (new, new), "both have ended");
}

#[test]
fn a_step_goes_on_while_it_waits_and_not_after_it_has_ended() {
    let mut r = room();
    let waits = r.step();
    r.note(waits, "Milch");
    r.s.engine.settle(&[waits]);
    let new = r.step();
    assert_eq!(r.s.engine.go_on(waits, new), waits);
    r.note(waits, "Brot");
    r.s.engine.settle(&[]);
    assert_eq!(r.s.engine.go_on(waits, new), new);
    assert_eq!(r.undo()["undone"].as_array().unwrap().len(), 2);
}

/// The first note makes the inbox. Something else is in there by the time the note is taken back.
#[test]
fn the_inbox_stays_when_the_first_note_goes_back() {
    let mut r = room();
    let step = r.step();
    r.note(step, "Milch");
    r.s.engine.settle(&[]);
    r.by_hand(|e| {
        let inbox = notes::known_inbox(e)?;
        note::create(e, inbox.as_deref(), "von Hand", "").map(drop)
    });
    let undone = r.undo();
    assert_eq!(names(&undone), [("note", "Milch", "created")]);
    assert_eq!(r.notes(), ["von Hand"]);
}

/// The notes, but what they write is followed by an error.
struct Broken(Arc<Workspace>);

impl Skill for Broken {
    fn manifest(&self) -> &'static str {
        "id = \"notes\"\npriority = 1"
    }

    fn language(&self, _code: &str) -> Option<&'static str> {
        Some("")
    }

    fn handle(&self, _intent: &str, _cx: &mut Cx) -> Option<Reply> {
        None
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        if action != "note.create" {
            return Some(Reply::done(""));
        }
        let step = cx.workspace_step().ok()?;
        self.0.try_edit(&step, |e| note::create(e, None, args.text("title").unwrap_or_default(), "")).unwrap();
        Some(Reply::failed(""))
    }
}

#[test]
fn looking_leaves_no_step_and_an_error_after_writing_leaves_one() {
    let mut r = room();
    r.s.engine.register(Box::new(Broken(r.ws.clone()))).unwrap();
    let step = r.step();
    assert_eq!(r.note(step, "kaputt")["ok"], false);
    r.s.engine.settle(&[]);
    assert_eq!(names(&r.undo()), [("note", "kaputt", "created")]);
    let asks = r.step();
    r.act(asks, "note.tree", json!({}));
    r.s.engine.settle(&[]);
    assert!(r.ws.open_steps().unwrap().is_empty());
}

#[test]
fn an_action_outside_of_a_step_ends_its_own() {
    let mut r = room();
    let args = json!({"title": "Milch"});
    r.s.engine.execute("note.create", args.as_object().unwrap(), "de", true);
    assert!(r.ws.open_steps().unwrap().is_empty());
    assert_eq!(r.notes(), ["Milch"]);
    assert_eq!(names(&r.undo()), [("note", "Milch", "created")]);
}

#[test]
fn a_request_that_only_looks_does_not_come_between() {
    let mut r = room();
    let waits = r.step();
    r.note(waits, "Milch");
    let looks = r.step();
    r.act(looks, "note.tree", json!({}));
    r.s.engine.settle(&[waits]);
    let new = r.step();
    assert_eq!(r.s.engine.go_on(waits, new), waits);
}

#[test]
fn what_was_taken_back_on_the_screen_is_not_taken_back_twice() {
    let mut r = room();
    for text in ["Brot", "Milch"] {
        let step = r.step();
        r.note(step, text);
        r.s.engine.settle(&[]);
    }
    let latest = r.ws.latest_step(Origin::Agent, 0, None).unwrap().unwrap();
    r.ws.undo(&latest.id).unwrap();
    assert_eq!(names(&r.undo()), [("note", "Brot", "created")]);
}

#[test]
fn the_changes_of_the_person_and_an_import_are_not_the_agents() {
    let mut r = room();
    r.by_hand(|e| note::create(e, None, "von Hand", "").map(drop));
    let import = r.ws.begin_step(Origin::Import, None, "").unwrap();
    r.ws.try_edit(&import, |e| note::create(e, None, "alt", "").map(drop)).unwrap();
    r.ws.end_step(&import).unwrap();
    assert_eq!(r.undo()["error"], "nothing_to_undo");
    assert_eq!(r.ws.step(&import).unwrap().state, State::Kept);
}

/// The whole chain: the agent makes a note and renames a tag it had, the person deletes the tag, and the agent takes its
/// step back.
#[test]
fn a_renamed_tag_that_is_gone_is_told_as_lost() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Brot");
    r.tag(first, "Brot", "laden");
    r.s.engine.settle(&[]);
    let step = r.step();
    r.note(step, "Milch");
    r.rename_tag(step, "laden", "Einkauf");
    r.s.engine.settle(&[]);
    r.delete_tag("Einkauf");
    let undone = r.undo();
    assert_eq!(names(&undone), [("note", "Milch", "created")]);
    assert_eq!(undone["lost"], json!([{"kind": "tag", "title": "Einkauf"}]));
    assert_eq!((undone["ok"].clone(), undone.get("changed")), (json!(true), None));
    assert_eq!(r.notes(), ["Brot"]);
}

#[test]
fn a_renamed_tag_that_is_gone_refuses_a_step_that_did_nothing_else() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Brot");
    r.tag(first, "Brot", "laden");
    r.s.engine.settle(&[]);
    let step = r.step();
    r.rename_tag(step, "laden", "Einkauf");
    r.s.engine.settle(&[]);
    r.delete_tag("Einkauf");
    let refused = r.undo();
    assert_eq!(refused, json!({"ok": false, "error": "changed_since", "rows": [{"kind": "tag", "title": "Einkauf", "reason": "changed"}]}));
    assert_eq!(r.undo(), refused, "the step can still be taken back once the tag is there again");
}

#[test]
fn a_tag_that_was_only_put_on_and_is_gone_leaves_nothing_to_do() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Brot");
    r.s.engine.settle(&[]);
    let step = r.step();
    r.tag(step, "Brot", "laden");
    r.s.engine.settle(&[]);
    r.delete_tag("laden");
    assert_eq!(r.undo(), json!({"ok": true, "undone": [], "changed": false}));
    assert_eq!(names(&r.undo()), [("note", "Brot", "created")], "the step counts as taken back");
}

#[test]
fn both_halves_of_a_sentence_go_back_together() {
    let mut r = room();
    r.s.say("Stell einen Timer auf 10 Minuten und notiere Milch");
    assert_eq!((r.notes().len(), r.timers().len(), r.ws.open_steps().unwrap().len()), (1, 1, 0));
    r.s.say("Mach das rückgängig");
    assert_eq!((r.notes().len(), r.timers().len()), (0, 0));
}

#[test]
fn the_workspace_knows_more_steps_than_the_engine_remembers() {
    let mut r = room();
    for n in 0..103 {
        let step = r.step();
        r.note(step, &format!("Notiz {n:03}"));
        r.s.engine.settle(&[]);
    }
    for n in (0..103).rev() {
        assert_eq!(names(&r.undo()), [("note", format!("Notiz {n:03}").as_str(), "created")]);
    }
    assert!(r.notes().is_empty());
}

/// The workspace, busy for every undo, when it is told for the first time what a step did elsewhere, and for the first step
/// that is to be ended.
struct Busy(Arc<Workspace>, AtomicBool, AtomicBool);

impl StepStore for Busy {
    fn begin_step(&self) -> Result<String, Refused> {
        StepStore::begin_step(self.0.as_ref())
    }
    fn is_open(&self, step: &str) -> bool {
        self.0.is_open(step)
    }
    fn has_changed(&self, step: &str) -> bool {
        self.0.has_changed(step)
    }
    fn set_outside(&self, step: &str, outside: &Value) -> Result<(), Refused> {
        if self.2.swap(false, Ordering::Relaxed) { Err(Refused::new("busy")) } else { StepStore::set_outside(self.0.as_ref(), step, outside) }
    }
    fn only_outside(&self, step: &str) -> Option<Value> {
        StepStore::only_outside(self.0.as_ref(), step)
    }
    fn end_step(&self, step: &str) -> Result<(), Refused> {
        if self.1.swap(false, Ordering::Relaxed) { Err(Refused::new("busy")) } else { StepStore::end_step(self.0.as_ref(), step) }
    }
    fn latest_step(&self, since_ms: i64, own: Option<&str>) -> Option<String> {
        StepStore::latest_step(self.0.as_ref(), since_ms, own)
    }
    fn undo(&self, _step: &str) -> Result<TakenBack, Refused> {
        Err(Refused::new("busy"))
    }
}

#[test]
fn a_busy_workspace_loses_no_step() {
    let mut r = room();
    let busy = Busy(r.ws.clone(), AtomicBool::new(true), AtomicBool::new(true));
    r.s.engine.set_workspace(Arc::new(busy), r.s.host.now_ms());
    let step = r.step();
    r.note(step, "Milch");
    r.timer(step, "Tee");
    assert!(r.ws.open_steps().unwrap()[0].effects.is_null(), "not told");
    r.s.engine.settle(&[]);
    assert_eq!(r.ws.open_steps().unwrap()[0].effects[0]["title"], "Tee", "told, but not ended");
    r.s.engine.settle(&[]);
    assert!(r.ws.open_steps().unwrap().is_empty(), "the next time it works");
    assert_eq!(r.undo(), json!({"ok": false, "error": "busy"}));
    assert_eq!((r.notes().len(), r.timers().len()), (1, 1));
    r.s.engine.set_workspace(r.ws.clone(), 0);
    assert_eq!(r.undo()["undone"].as_array().unwrap().len(), 2);
}

#[test]
fn without_a_workspace_there_is_no_step_in_it() {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    let mut s = Session::new(now.timestamp().as_millisecond(), "Europe/Berlin", "de");
    let ws = s.workspace.clone();
    s.engine = iris_skills::engine(s.host.clone(), s.store.clone()).unwrap();
    let mut r = Room { s, ws };
    let step = r.step();
    assert_eq!(r.note(step, "Milch"), json!({"ok": false, "error": "unavailable"}));
    assert_eq!(r.undo()["error"], "nothing_to_undo");
}

/// The person takes the agent's step back on the screen.
fn back_on_the_screen(r: &Room) {
    let id = r.ws.open_steps().unwrap().remove(0).id;
    r.ws.undo(&id).unwrap();
}

#[test]
fn a_yes_after_an_undo_on_the_screen_begins_a_new_step() {
    let mut r = room();
    let waits = r.step();
    r.note(waits, "Milch");
    r.timer(waits, "Tee");
    r.s.engine.settle(&[waits]);
    back_on_the_screen(&r);
    let new = r.step();
    assert_eq!(r.s.engine.go_on(waits, new), new);
    assert_eq!(r.note(new, "Brot")["ok"], true);
    r.s.engine.settle(&[]);
    assert_eq!(names(&r.undo()), [("note", "Brot", "created")]);
    assert_eq!(names(&r.undo()), [("timer", "Tee", "created")], "what the undo on the screen has left");
    assert_eq!(r.undo()["error"], "nothing_to_undo");
}

#[test]
fn a_request_goes_on_after_an_undo_on_the_screen() {
    let mut r = room();
    let step = r.step();
    r.note(step, "Milch");
    r.timer(step, "Tee");
    back_on_the_screen(&r);
    assert_eq!(r.note(step, "Brot")["ok"], true);
    r.s.engine.settle(&[]);
    assert!(r.ws.open_steps().unwrap().is_empty());
    let known = r.ws.latest_step(Origin::Agent, 0, None).unwrap().unwrap().effects;
    assert_eq!(known, json!([{"kind": "timer", "title": "Tee", "was": "created"}]), "for after a restart");
    assert_eq!(names(&r.undo()), [("timer", "Tee", "created"), ("note", "Brot", "created")]);
    assert_eq!(r.undo()["error"], "nothing_to_undo");
}

#[test]
fn offline_the_reason_is_said_when_the_person_has_changed_the_note() {
    let mut r = room();
    let step = r.step();
    r.note(step, "Milch");
    r.s.engine.settle(&[]);
    r.by_hand(|e| {
        let id = notes::all(e)?.remove(0).0.id;
        note::set_text(e, &id, "von Hand")
    });
    let says = "Das hat sich seitdem geändert, deshalb lasse ich es, wie es ist.";
    assert_eq!(r.s.say("Rückgängig").text, says);
    assert_eq!(restarted(r).s.say("Rückgängig").text, says);
}

#[test]
fn what_a_request_does_after_an_undo_on_the_screen_is_known_after_a_restart() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Brot");
    r.s.engine.settle(&[]);
    let step = r.step();
    r.note(step, "Milch");
    back_on_the_screen(&r);
    call(&mut r, step);
    let mut r = restarted(r);
    assert_eq!(r.undo()["not_undone"], json!([{"did": "call.start", "contact": "Alex"}]));
    assert_eq!(r.notes(), ["Brot"]);
}

#[test]
fn what_an_undo_on_the_screen_has_left_stays_the_last_request_when_it_cannot_go_back() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Brot");
    r.s.engine.settle(&[]);
    let step = r.step();
    r.note(step, "Milch");
    call(&mut r, step);
    back_on_the_screen(&r);
    r.s.engine.settle(&[]);
    assert_eq!(r.undo()["error"], "cannot_undo");
    assert_eq!(restarted(r).undo()["error"], "cannot_undo", "the note from before is not meant");
}
