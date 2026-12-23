//! What a language model gets for a timer sequence, which one an action reaches, and what can be taken back. Against the
//! real engine; the names are invented; now is Wednesday, 2026-11-18, 14:00 in Berlin. Handling one without a model is
//! in `specs/timer_sequence.spec`, how it moves in `specs/timer_sequence.json`.

use iris_cli::Session;
use iris_core::actions::{registry, Reject};
use iris_core::{Entry, EntryKind};
use jiff::Zoned;
use serde_json::{json, Value};

fn session() -> Session {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    Session::new(now.timestamp().as_millisecond(), "Europe/Berlin", "de")
}

/// Calls `action` as the tool loop does, checked, and returns what the model gets.
fn call(s: &mut Session, action: &str, mut args: Value) -> Value {
    args["type"] = json!(action);
    let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
    let now = jiff::Timestamp::from_millisecond(s.host.0.lock().unwrap().now_ms).unwrap().in_tz("Europe/Berlin").unwrap();
    let checked = registry().check(&args, &all, &now).unwrap_or_else(|e| panic!("not valid: {args}: {e:?}"));
    let result = s.engine.execute(&checked.id, &checked.args, "de", true).tool_result();
    assert!(!s.engine.has_question(), "{action} asks although nobody can answer inside the loop");
    result
}

fn later(s: &Session, seconds: i64) {
    s.host.0.lock().unwrap().now_ms += seconds * 1000;
}

/// Its time has come: the phone reports the one timer that has steps.
fn rings(s: &mut Session) {
    let id = s.store.all(Some(EntryKind::Timer)).into_iter().find(|t| t.sequence.is_some()).unwrap().id;
    s.engine.fired(&id);
}

fn cooking() -> Value {
    json!({"label": "kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "ziehen lassen", "seconds": 300}]})
}

/// Three steps, the first one waits.
fn water() -> Value {
    json!({"steps": [{"name": "Wasser", "seconds": 480, "wait": true}, {"name": "Nudeln", "seconds": 600}, {"seconds": 60}]})
}

fn only(s: &Session) -> Entry {
    let mut all = s.store.all(Some(EntryKind::Timer));
    assert_eq!(all.len(), 1);
    all.remove(0)
}

#[test]
fn the_model_learns_what_was_understood_and_where_it_stands() {
    let mut s = session();
    let started = json!({"ok": true, "label": "Kochen", "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "Ziehen lassen", "seconds": 300}], "seconds": 900, "ends_at": "2026-11-18T14:15"});
    assert_eq!(call(&mut s, "timer.sequence", cooking()), started);
    later(&s, 240);
    let first = json!({"label": "Kochen", "step": {"number": 1, "of": 2, "name": "Nudeln", "left_seconds": 360, "ends_at": "2026-11-18T14:10"}, "left_seconds": 660, "ends_at": "2026-11-18T14:15"});
    assert_eq!(call(&mut s, "timer.show", json!({})), json!({"ok": true, "timers": [first]}));
    let paused = json!({"ok": true, "label": "Kochen", "step": {"number": 1, "of": 2, "name": "Nudeln", "left_seconds": 360}, "left_seconds": 660, "paused": true});
    assert_eq!(call(&mut s, "timer.pause", json!({})), paused);
    let second = json!({"ok": true, "label": "Kochen", "step": {"number": 2, "of": 2, "name": "Ziehen lassen", "left_seconds": 300, "ends_at": "2026-11-18T14:09"}, "left_seconds": 300, "ends_at": "2026-11-18T14:09"});
    assert_eq!(call(&mut s, "timer.skip", json!({})), second);
    // longer is the step that runs, not the ones after it
    let longer = call(&mut s, "timer.extend", json!({"seconds": 60}));
    assert_eq!((&longer["added_seconds"], &longer["step"]["left_seconds"], only(&s).duration_ms), (&json!(60), &json!(360), 300_000));
    assert_eq!(call(&mut s, "timer.skip", json!({})), json!({"ok": true, "label": "Kochen", "finished": true}));
    assert!(s.store.all(None).is_empty() && s.host.0.lock().unwrap().scheduled.is_empty());
    assert_eq!(call(&mut s, "timer.skip", json!({})), json!({"ok": false, "error": "not_found", "timers": []}));
}

#[test]
fn rounds_are_counted_and_the_whole_time_is_that_of_all_rounds() {
    let mut s = session();
    let sport = json!({"rounds": 8, "steps": [{"name": "Übung", "seconds": 20}, {"name": "Pause", "seconds": 10}]});
    let started = call(&mut s, "timer.sequence", sport);
    assert_eq!((&started["rounds"], &started["seconds"], &started["ends_at"], started.get("label")), (&json!(8), &json!(240), &json!("2026-11-18T14:04"), None));
    for _ in 0..3 {
        let due = only(&s).due_at.unwrap();
        s.host.0.lock().unwrap().now_ms = due;
        rings(&mut s);
    }
    let shown = call(&mut s, "timer.show", json!({}));
    assert_eq!((&shown["timers"][0]["round"], &shown["timers"][0]["step"]["number"], &shown["timers"][0]["left_seconds"]), (&json!({"number": 2, "of": 8}), &json!(2), &json!(190)));
}

#[test]
fn no_end_is_told_while_the_user_is_still_needed() {
    let mut s = session();
    let started = call(&mut s, "timer.sequence", water());
    assert_eq!((&started["seconds"], started.get("ends_at"), &started["steps"][0]["wait"], started["steps"][1].get("wait")), (&json!(1140), None, &json!(true), None));
    later(&s, 500);
    // over, although the phone has not reported it yet
    let waiting = json!({"step": {"number": 1, "of": 3, "name": "Wasser"}, "waiting": true});
    assert_eq!(call(&mut s, "timer.show", json!({})), json!({"ok": true, "timers": [waiting]}));
    rings(&mut s);
    assert_eq!(call(&mut s, "timer.show", json!({})), json!({"ok": true, "timers": [waiting]}));
    assert_eq!(call(&mut s, "timer.pause", json!({}))["changed"], json!(false));
    let on = call(&mut s, "timer.resume", json!({}));
    assert_eq!((&on["step"]["number"], &on["step"]["left_seconds"], &on["left_seconds"]), (&json!(2), &json!(600), &json!(660)));
}

#[test]
fn steps_beyond_the_limits_start_nothing_and_the_model_learns_the_limit() {
    let steps = |n: usize, seconds: i64| (0..n).map(|_| json!({"seconds": seconds})).collect::<Vec<_>>();
    let refused = [
        (json!({"steps": steps(1, 60), "rounds": 3}), json!({"ok": false, "error": "too_few_steps", "min_steps": 2})),
        (json!({"steps": steps(11, 60), "rounds": 10}), json!({"ok": false, "error": "too_many_steps", "steps": 110, "max_steps": 100})),
        (json!({"steps": steps(2, 7200), "rounds": 7}), json!({"ok": false, "error": "too_long", "seconds": 100_800, "max_seconds": 86_400})),
    ];
    for (args, want) in refused {
        let mut s = session();
        assert_eq!(call(&mut s, "timer.sequence", args), want);
        assert!(s.store.all(None).is_empty() && s.host.0.lock().unwrap().scheduled.is_empty());
    }
    // the rest is refused before the skill, with the place of the value
    let all = ["timer.sequence".to_string()];
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    for (steps, rounds, reason, at) in [(steps(21, 60), 1, Reject::Count, "steps"), (steps(2, 9), 1, Reject::Duration, "steps[0].seconds"), (steps(2, 60), 21, Reject::Number, "rounds")] {
        let error = registry().check(&json!({"type": "timer.sequence", "steps": steps, "rounds": rounds}), &all, &now).unwrap_err();
        assert_eq!((error.reason, error.at.as_deref()), (reason, Some(at)));
    }
}

#[test]
fn a_sequence_that_will_not_ring_is_not_started() {
    for (mode, want) in [("denied", json!({"ok": false, "error": "denied", "permission": "own_notifications"})), ("failed", json!({"ok": false, "error": "failed"}))] {
        let mut s = session();
        s.host.0.lock().unwrap().ring_mode = mode.into();
        assert_eq!(call(&mut s, "timer.sequence", cooking()), want);
        assert!(s.store.all(None).is_empty());
        assert_eq!(call(&mut s, "entry.undo", json!({}))["error"], "nothing_to_undo");
    }
    let mut s = session();
    s.host.0.lock().unwrap().ring_mode = "late".into();
    assert_eq!(call(&mut s, "timer.sequence", cooking())["may_ring_late"], true);
    s.host.0.lock().unwrap().ring_mode = "denied".into();
    let skipped = call(&mut s, "timer.skip", json!({}));
    assert_eq!((&skipped["ok"], &skipped["will_ring"]), (&json!(true), &json!(false)));
}

#[test]
fn the_name_of_a_step_reaches_its_sequence_unless_a_timer_has_that_name() {
    let mut s = session();
    call(&mut s, "timer.sequence", cooking());
    call(&mut s, "timer.set", json!({"seconds": 360, "label": "Eier"}));
    let named = |v: &Value| v["timers"].as_array().unwrap().iter().map(|t| t["label"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(named(&call(&mut s, "timer.show", json!({"label": "nudeln"}))), ["Kochen"]);
    assert_eq!(call(&mut s, "timer.pause", json!({"label": "Nudeln"}))["label"], "Kochen");
    call(&mut s, "timer.set", json!({"seconds": 360, "label": "Nudeln"}));
    assert_eq!(named(&call(&mut s, "timer.show", json!({"label": "Nudeln"}))), ["Nudeln"]);
    assert_eq!(call(&mut s, "timer.cancel", json!({"label": "Nudeln"}))["cancelled"][0]["label"], "Nudeln");
    // a plain timer has no next step: only sequences are meant
    assert_eq!(call(&mut s, "timer.skip", json!({"label": "Eier"}))["error"], "not_found");
    assert_eq!(call(&mut s, "timer.skip", json!({}))["label"], "Kochen");
}

#[test]
fn a_step_name_in_two_sequences_is_unclear_and_each_can_be_chosen() {
    let mut s = session();
    for label in ["Pasta", "Suppe"] {
        call(&mut s, "timer.sequence", json!({"label": label, "steps": [{"name": "Nudeln", "seconds": 600}, {"name": "Ruhen", "seconds": 60}]}));
    }
    for action in ["timer.skip", "timer.cancel"] {
        let unclear = call(&mut s, action, json!({"label": "Nudeln"}));
        assert_eq!((&unclear["error"], unclear["choices"].as_array().unwrap().len()), (&json!("ambiguous"), 2), "{action}");
    }
    let choices = call(&mut s, "timer.skip", json!({}))["choices"].clone();
    let (label, id) = (&choices[1]["label"], &choices[1]["id"]);
    let skipped = call(&mut s, "timer.skip", json!({"id": id}));
    assert_eq!((&skipped["label"], &skipped["step"]["number"]), (label, &json!(2)));
}

#[test]
fn a_change_is_taken_back_only_while_the_sequence_stands_where_it_was_left() {
    let undo = |s: &mut Session| call(s, "entry.undo", json!({}));
    let start = || {
        let mut s = session();
        call(&mut s, "timer.sequence", cooking());
        later(&s, 240);
        s
    };
    // six minutes of the first step were left when it was paused, skipped or cancelled: they count from now
    for (action, args) in [("timer.pause", json!({})), ("timer.skip", json!({})), ("timer.cancel", json!({}))] {
        let mut s = start();
        call(&mut s, action, args);
        later(&s, 200);
        assert_eq!(undo(&mut s)["ok"], true, "{action}");
        let back = only(&s);
        let now = s.host.0.lock().unwrap().now_ms;
        assert_eq!((back.sequence.as_ref().unwrap().at, back.remaining_ms, back.left_ms(now)), (0, 0, 360_000), "{action}");
        assert_eq!(s.host.0.lock().unwrap().scheduled, [back.id], "{action}");
    }
    // a pause lasts as long as it likes; a cancelled sequence comes back however late
    let mut s = start();
    call(&mut s, "timer.pause", json!({}));
    later(&s, 590);
    assert_eq!(undo(&mut s)["ok"], true);
    // an extension is taken off again, the step ends when it was to end
    let mut s = start();
    let due = only(&s).due_at;
    call(&mut s, "timer.extend", json!({"seconds": 300}));
    later(&s, 100);
    assert_eq!(undo(&mut s)["ok"], true);
    assert_eq!(only(&s).due_at, due);

    let moved_on = json!({"ok": false, "error": "moved_on", "kind": "timer", "title": "Kochen"});
    // without the extension the step would be over by now
    let mut s = start();
    call(&mut s, "timer.extend", json!({"seconds": 300}));
    later(&s, 400);
    let before = only(&s);
    assert_eq!(undo(&mut s), moved_on);
    assert_eq!(only(&s), before);
    // it went on by itself, with and without the phone's report
    for report in [true, false] {
        let mut s = start();
        call(&mut s, "timer.extend", json!({"seconds": 10}));
        later(&s, 370);
        if report {
            rings(&mut s);
        }
        let before = only(&s);
        assert_eq!(undo(&mut s), moved_on);
        assert_eq!(only(&s), before, "nothing changed");
    }
    // it is over: it does not come back to life
    let mut s = start();
    call(&mut s, "timer.skip", json!({}));
    later(&s, 300);
    rings(&mut s);
    assert_eq!(undo(&mut s), moved_on);
    assert!(s.store.all(None).is_empty());
}

#[test]
fn going_on_from_a_wait_can_be_taken_back_to_the_wait() {
    let mut s = session();
    call(&mut s, "timer.sequence", water());
    later(&s, 480);
    rings(&mut s);
    call(&mut s, "timer.resume", json!({}));
    later(&s, 30);
    assert_eq!(call(&mut s, "entry.undo", json!({}))["ok"], true);
    assert!(only(&s).waits() && s.host.0.lock().unwrap().scheduled.is_empty());
}

#[test]
fn its_start_is_taken_back_also_after_it_went_on() {
    let mut s = session();
    call(&mut s, "timer.sequence", json!({"label": "Kurz", "steps": [{"seconds": 60}, {"seconds": 600}]}));
    later(&s, 60);
    rings(&mut s);
    assert_eq!(call(&mut s, "entry.undo", json!({})), json!({"ok": true, "undone": [{"kind": "timer", "title": "Kurz", "was": "created"}]}));
    assert!(s.store.all(None).is_empty() && s.host.0.lock().unwrap().scheduled.is_empty());
}
