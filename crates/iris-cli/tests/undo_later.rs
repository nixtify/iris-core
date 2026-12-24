//! "Undo" minutes later, after a restart, or when something stays: it still means the last request and names what stays.

mod workspace_room;

use iris_cli::Session;
use iris_core::Host;
use serde_json::json;
use workspace_room::*;

#[test]
fn after_ten_minutes_the_notes_go_back_and_the_timer_is_named() {
    let mut r = room();
    let step = r.step();
    r.note(step, "Milch");
    r.timer(step, "Tee");
    r.act(step, "device.dnd", json!({"on": true}));
    r.s.engine.settle(&[]);
    r.later(11 * MINUTE);
    let undone = r.undo();
    assert_eq!(names(&undone), [("note", "Milch", "created")]);
    assert_eq!(undone["not_undone"], json!([{"kind": "timer", "title": "Tee", "was": "created"}, {"kind": "phone_settings"}]));
    assert_eq!((undone["ok"].clone(), undone.get("phone_settings")), (json!(true), None));
    assert_eq!((r.notes().len(), r.timers()), (0, vec!["Tee".to_string()]));
    assert!(r.s.host.0.lock().unwrap().restored.is_empty());
}

#[test]
fn the_timer_is_named_too_while_the_step_waits() {
    let mut r = room();
    let step = r.step();
    r.note(step, "Milch");
    r.timer(step, "Tee");
    r.s.engine.settle(&[step]);
    r.later(11 * MINUTE);
    assert_eq!(r.undo()["not_undone"], json!([{"kind": "timer", "title": "Tee", "was": "created"}]));
}

#[test]
fn after_a_restart_the_workspace_knows_the_step_and_what_else_it_did() {
    let mut r = room();
    let began = r.s.host.now_ms();
    let step = r.step();
    r.note(step, "Milch");
    r.timer(step, "Tee");
    r.s.engine.settle(&[]);
    r.later(MINUTE);
    let Room { s, ws } = r;
    let again = Session::with_store(s.host.now_ms(), "Europe/Berlin", "de", s.store.clone());
    let mut r = room_over(again, ws);
    assert_eq!(r.undo()["error"], "nothing_to_undo", "it was before this conversation");
    r.s.engine.conversation_began(began);
    let undone = r.undo();
    assert_eq!(names(&undone), [("note", "Milch", "created")]);
    assert_eq!(undone["not_undone"], json!([{"kind": "timer", "title": "Tee", "was": "created"}]));
    assert_eq!((r.notes().len(), r.timers()), (0, vec!["Tee".to_string()]));
    assert_eq!(r.undo()["error"], "nothing_to_undo");
}

#[test]
fn what_stays_is_named_beside_the_notes_that_go_back() {
    let mut r = room();
    let step = r.step();
    r.note(step, "Milch");
    r.timer(step, "Tee");
    call(&mut r, step);
    r.s.engine.settle(&[]);
    let undone = r.undo();
    assert_eq!(names(&undone), [("timer", "Tee", "created"), ("note", "Milch", "created")]);
    assert_eq!(undone["not_undone"], json!([{"did": "call.start", "contact": "Alex"}]));
}

#[test]
fn a_note_from_before_the_last_request_stays_however_late_the_undo_comes() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Milch");
    let step = r.step();
    r.timer(step, "Tee");
    r.s.engine.settle(&[]);
    r.later(11 * MINUTE);
    for _ in 0..2 {
        let result = r.undo();
        assert_eq!((&result["error"], &result["not_undone"][0]["title"]), (&json!("cannot_undo"), &json!("Tee")), "{result}");
        assert_eq!((r.notes().len(), r.timers().len()), (1, 1));
    }
}

#[test]
fn after_a_restart_the_last_request_is_still_the_last_also_without_a_note() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Milch");
    r.s.engine.settle(&[]);
    let step = r.step();
    r.timer(step, "Tee");
    call(&mut r, step);
    r.s.engine.settle(&[]);
    let mut r = restarted(r);
    for _ in 0..2 {
        let stays = json!([{"kind": "timer", "title": "Tee", "was": "created"}, {"did": "call.start", "contact": "Alex"}]);
        assert_eq!(r.undo(), json!({"ok": false, "error": "cannot_undo", "not_undone": stays}));
        assert_eq!((r.notes().len(), r.timers().len()), (1, 1));
    }
    assert!(r.s.say("Rückgängig").text.contains("der Timer, der Anruf"));
}

#[test]
fn what_went_back_before_a_restart_does_not_stand_in_the_way() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Milch");
    r.s.engine.settle(&[]);
    let step = r.step();
    r.timer(step, "Tee");
    r.s.engine.settle(&[]);
    assert_eq!(names(&r.undo()), [("timer", "Tee", "created")]);
    let mut r = restarted(r);
    assert_eq!(names(&r.undo()), [("note", "Milch", "created")]);
}

#[test]
fn a_request_that_waited_when_the_app_ended_is_known_too() {
    let mut r = room();
    let first = r.step();
    r.note(first, "Milch");
    let waits = r.step();
    r.timer(waits, "Tee");
    r.s.engine.settle(&[waits]);
    assert_eq!(r.ws.open_steps().unwrap().len(), 1, "it can still go on");
    let new = r.step();
    assert_eq!(r.s.engine.go_on(waits, new), waits);
    let mut r = restarted(r);
    assert_eq!(r.undo()["not_undone"][0]["title"], "Tee");
    assert_eq!(r.notes(), ["Milch"]);
}

#[test]
fn a_request_that_goes_on_after_it_was_told_is_told_again() {
    let mut r = room();
    let waits = r.step();
    r.timer(waits, "Tee");
    r.s.engine.settle(&[waits]);
    call(&mut r, waits);
    r.s.engine.settle(&[]);
    assert!(r.ws.open_steps().unwrap().is_empty());
    assert_eq!(restarted(r).undo()["not_undone"].as_array().unwrap().len(), 2);
}

#[test]
fn a_request_that_left_nothing_leaves_no_step() {
    let mut r = room();
    let step = r.step();
    r.timer(step, "Tee");
    let timer = r.s.engine.store().all(None).remove(0);
    r.s.engine.store().delete(&timer.id);
    r.s.engine.settle(&[]);
    assert!(r.ws.open_steps().unwrap().is_empty());
    assert_eq!(restarted(r).undo()["error"], "nothing_to_undo");
}

#[test]
fn an_undo_does_not_reach_into_an_earlier_conversation() {
    let mut r = room();
    let step = r.step();
    r.note(step, "Milch");
    r.s.engine.settle(&[]);
    r.later(MINUTE);
    r.s.engine.conversation_began(r.s.host.now_ms());
    assert_eq!(r.undo()["error"], "nothing_to_undo");
    assert_eq!(r.notes(), ["Milch"]);
}

#[test]
fn what_was_deleted_or_changed_too_long_ago_is_not_said_to_stay() {
    for (action, args, says) in [
        ("timer.set", json!({"seconds": 7200, "label": "Eier"}), "Das kann ich nicht zurücknehmen: der Timer. Ich habe nichts geändert."),
        ("timer.cancel", json!({}), "Das kann ich nicht zurücknehmen: das Löschen des Timers. Ich habe nichts geändert."),
        ("timer.extend", json!({"seconds": 60}), "Das kann ich nicht zurücknehmen: die Änderung am Timer. Ich habe nichts geändert."),
    ] {
        let mut r = room();
        let first = r.step();
        r.timer(first, "Tee");
        let step = r.step();
        assert_eq!(r.act(step, action, args)["ok"], true, "{action}");
        r.s.engine.settle(&[]);
        r.later(11 * MINUTE);
        assert_eq!(r.s.say("Rückgängig").text, says);
        assert_eq!(restarted(r).s.say("Rückgängig").text, says, "after a restart");
    }
}

#[test]
fn what_a_request_took_back_itself_after_it_was_told_is_not_named() {
    let mut r = room();
    let waits = r.step();
    r.note(waits, "Milch");
    r.timer(waits, "Tee");
    r.s.engine.settle(&[waits]);
    assert_eq!(r.act(waits, "timer.cancel", json!({"label": "Tee"}))["ok"], true);
    r.s.engine.settle(&[]);
    let undone = restarted(r).undo();
    assert_eq!((names(&undone), undone.get("not_undone")), (vec![("note", "Milch", "created")], None));
}

/// The app may end while the model still thinks, or while the call it has started is in front.
#[test]
fn a_request_in_which_the_app_ended_is_still_the_last_one() {
    let timer = json!({"kind": "timer", "title": "Tee", "was": "created"});
    for stays in [timer, json!({"did": "call.start", "contact": "Alex"})] {
        let mut r = room();
        let first = r.step();
        r.note(first, "Brot");
        r.s.engine.settle(&[]);
        let step = r.step();
        if stays["did"].is_null() { r.timer(step, "Tee") } else { call(&mut r, step) }
        let mut r = restarted(r);
        assert_eq!(r.undo(), json!({"ok": false, "error": "cannot_undo", "not_undone": [stays]}));
        assert_eq!(r.notes(), ["Brot"]);
    }
}

#[test]
fn what_a_request_did_beside_its_note_is_known_when_the_app_ended_in_it() {
    let mut r = room();
    let step = r.step();
    r.note(step, "Milch");
    call(&mut r, step);
    r.timer(step, "Tee");
    let undone = restarted(r).undo();
    assert_eq!(names(&undone), [("note", "Milch", "created")]);
    assert_eq!(undone["not_undone"], json!([{"kind": "timer", "title": "Tee", "was": "created"}, {"did": "call.start", "contact": "Alex"}]));
}

#[test]
fn a_request_that_took_back_all_it_did_is_forgotten_in_the_workspace_too() {
    for waits in [true, false] {
        let mut r = room();
        let first = r.step();
        r.note(first, "Brot");
        r.s.engine.settle(&[]);
        let step = r.step();
        r.timer(step, "Tee");
        if waits {
            r.s.engine.settle(&[step]);
        }
        assert_eq!(r.act(step, "timer.cancel", json!({"label": "Tee"}))["ok"], true);
        assert!(r.ws.open_steps().unwrap()[0].effects.is_null(), "also when the app ends now");
        r.s.engine.settle(&[]);
        assert!(r.ws.open_steps().unwrap().is_empty());
        assert_eq!(names(&r.undo()), [("note", "Brot", "created")]);
        assert_eq!(r.undo()["error"], "nothing_to_undo");
    }
}

#[test]
fn a_long_list_of_what_stays_is_counted_and_hides_nothing() {
    let mut r = room();
    let first = r.step();
    r.timer(first, "Eier");
    let step = r.step();
    for i in 0..14 {
        r.timer(step, &format!("Tee {i}"));
    }
    assert_eq!(r.act(step, "timer.cancel", json!({"label": "Eier"}))["ok"], true);
    for _ in 0..12 {
        call(&mut r, step);
    }
    r.s.engine.did(step, "alarm.set", json!({"time": "07:00"}).as_object().unwrap());
    r.s.engine.settle(&[]);
    r.later(11 * MINUTE);
    let says = "Das kann ich nicht zurücknehmen: der Timer, das Löschen des Timers, der Anruf, der Wecker. Ich habe nichts geändert.";
    let check = |r: &mut Room| {
        let result = r.undo();
        let stays = result["not_undone"].as_array().unwrap();
        assert_eq!((stays.len(), &stays[20]), (21, &json!({"more": 8})), "{result}");
        assert_eq!((&stays[1]["was"], &stays[11]["did"]), (&json!("deleted"), &json!("alarm.set")), "{result}");
        assert_eq!(r.s.say("Rückgängig").text, says);
    };
    check(&mut r);
    check(&mut restarted(r));
}

#[test]
fn what_stays_is_counted_right_away_too() {
    let mut r = room();
    let step = r.step();
    r.note(step, "Milch");
    for _ in 0..12 {
        call(&mut r, step);
    }
    r.s.engine.settle(&[]);
    let undone = r.undo();
    let stays = undone["not_undone"].as_array().unwrap();
    assert_eq!((stays.len(), &stays[10]), (11, &json!({"more": 2})), "{undone}");
}
