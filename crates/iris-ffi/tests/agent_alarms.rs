//! Turning an alarm off through the whole tool loop (`agent_turn`, `agent_confirm`): the yes concerns the alarm the
//! question was about, in the state it was in. Once that one has rung and is off, or it may belong to another app, the
//! clock app is asked for nothing: rather an alarm too many than one too few. The offline dialog is in
//! `iris-cli/tests/alarm_dismissal.rs`.

mod common;

use common::*;
use serde_json::{json, Value};

const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;
/// A daily alarm: Thursday, 2026-11-19, 06:45, and the day after.
const ALARM: i64 = NOW + (16 * 60 + 45) * MINUTE;
const FRIDAY: i64 = ALARM + DAY;

/// The phone at a moment.
#[derive(Clone, Copy, Debug)]
struct At {
    now: i64,
    next: Option<i64>,
    app: &'static str,
    ringing: bool,
}

/// At `now` the clock app's alarm at `next` is the next one.
fn quiet(now: i64, next: impl Into<Option<i64>>) -> At {
    At { now, next: next.into(), app: "clock", ringing: false }
}

/// The same while something rings.
fn rings(now: i64, next: impl Into<Option<i64>>) -> At {
    At { ringing: true, ..quiet(now, next) }
}

fn of(app: &'static str, at: At) -> At {
    At { app, ..at }
}

fn set(fake: &Fake, at: At) {
    let mut w = fake.0.lock().unwrap();
    (w.later, w.next_alarm, w.next_app, w.ringing) = (at.now - NOW, at.next, at.app, at.ringing);
}

/// The model calls `alarm_dismiss` with `args` while the phone is as `at`: what the user is asked about.
fn question(args: &Value, at: At) -> Value {
    let (core, fake) = asked("alarm_dismiss", args.clone(), vec![]);
    set(&fake, at);
    let r = turn(&core, "Schalte den Wecker aus");
    assert_eq!(r["kind"], "confirm", "{args} {at:?}: {r}");
    r["args"].clone()
}

/// The same when there is nothing to ask about: what the model reads. The clock app is asked for nothing.
fn refused(args: &Value, at: At) -> Value {
    let (core, fake) = asked("alarm_dismiss", args.clone(), vec![]);
    set(&fake, at);
    let r = turn(&core, "Schalte den Wecker aus");
    assert_eq!(r["kind"], "answer", "{args} {at:?}: {r}");
    assert!(fake.0.lock().unwrap().device.is_empty(), "{args} {at:?}");
    told(&fake)
}

/// Asked while the phone is as `then`, confirmed as it is `now`: what the model reads, and what the clock app was asked for.
fn confirmed(args: &Value, then: At, now: At) -> (Value, Vec<Value>) {
    let (core, fake) = asked("alarm_dismiss", args.clone(), vec![]);
    set(&fake, then);
    assert_eq!(turn(&core, "Schalte den Wecker aus")["kind"], "confirm", "{args} {then:?}");
    set(&fake, now);
    yes(&core);
    let device = fake.0.lock().unwrap().device.clone();
    (told(&fake), device)
}

fn with(result: &Value, more: Value) -> Value {
    let mut result = result.clone();
    result.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    result
}

fn not_found(more: Value) -> Value {
    with(&json!({"ok": false, "error": "not_found", "dismissed": false}), more)
}

fn on_friday(more: Value) -> Value {
    with(&json!({"next": "2026-11-20T06:45", "next_day": "fri tomorrow"}), more)
}

/// Without a time and with the one of the daily alarm, and what the clock app is then asked for.
fn both() -> [(Value, Value); 2] {
    [(json!({}), json!({"action": "dismiss_alarm"})), (json!({"time": "06:45"}), json!({"action": "dismiss_alarm", "hour": 6, "minute": 45}))]
}

#[test]
fn the_question_says_when_the_alarm_rings() {
    let before = ALARM - MINUTE;
    assert_eq!(question(&json!({}), quiet(before, ALARM)), json!({"at": "2026-11-19T06:45"}));
    // the phone's next alarm has the time the user named: that is the one, whatever the day
    assert_eq!(question(&json!({"time": "06:45"}), quiet(before, ALARM)), json!({"time": "06:45", "at": "2026-11-19T06:45"}));
    assert_eq!(question(&json!({"time": "06:45"}), quiet(before, FRIDAY)), json!({"time": "06:45", "at": "2026-11-20T06:45"}));
    // any other: whether it rings today, nobody knows, and the question has no day
    assert_eq!(question(&json!({"time": "07:30"}), quiet(before, ALARM)), json!({"time": "07:30"}));
    assert_eq!(question(&json!({"time": "07:30"}), of("other", quiet(before, ALARM))), json!({"time": "07:30"}));
    // whose the next one is, the phone does not tell: the clock app takes a time all the same
    assert_eq!(question(&json!({"time": "06:45"}), of("unknown", quiet(before, ALARM))), json!({"time": "06:45"}));
}

#[test]
fn while_something_rings_the_question_says_so_and_what_else_it_could_hit() {
    let now = ALARM + MINUTE;
    let ask = |args: Value, at: At| question(&args, at);
    assert_eq!(ask(json!({}), rings(now, FRIDAY)), json!({"ringing": true, "next": "2026-11-20T06:45"}));
    assert_eq!(ask(json!({}), rings(now, None)), json!({"ringing": true}));
    // the next one is not the clock app's: when that one's rings, nobody knows
    assert_eq!(ask(json!({}), of("other", rings(now, FRIDAY))), json!({"ringing": true, "other_app": true}));
    assert_eq!(ask(json!({}), of("unknown", rings(now, FRIDAY))), json!({"ringing": true, "app_unknown": true}));
    assert_eq!(ask(json!({"time": "06:45"}), rings(now, FRIDAY)), json!({"time": "06:45", "ringing": true, "next": "2026-11-20T06:45"}));
    assert_eq!(ask(json!({"time": "07:30"}), rings(now, FRIDAY)), json!({"time": "07:30", "ringing": true}));
    assert_eq!(ask(json!({"time": "06:45"}), rings(now, None)), json!({"time": "06:45", "ringing": true}));
}

#[test]
fn a_yes_to_an_alarm_that_is_as_it_was_turns_it_off() {
    for (args, request) in both() {
        let done = with(&json!({"ok": true, "confirmed": false}), args.clone());
        for (then, now) in [
            (quiet(ALARM - MINUTE, ALARM), quiet(ALARM - 1, ALARM)),
            // it rings, at the question and at the yes; with and without one after it
            (rings(ALARM + MINUTE, FRIDAY), rings(ALARM + 2 * MINUTE, FRIDAY)),
            (rings(ALARM + MINUTE, None), rings(ALARM + 2 * MINUTE, None)),
            (of("other", rings(ALARM + MINUTE, FRIDAY)), of("other", rings(ALARM + 2 * MINUTE, FRIDAY))),
        ] {
            // the result has no time the user did not name, and does not claim that the alarm is off
            assert_eq!(confirmed(&args, then, now), (done.clone(), vec![request.clone()]), "{args}, {then:?}, {now:?}");
        }
    }
    // a named time that is not the next alarm's
    let done = json!({"ok": true, "time": "07:30", "confirmed": false});
    let request = vec![json!({"action": "dismiss_alarm", "hour": 7, "minute": 30})];
    let named = json!({"time": "07:30"});
    assert_eq!(confirmed(&named, quiet(ALARM - MINUTE, ALARM), quiet(ALARM + 5 * MINUTE, FRIDAY)), (done.clone(), request.clone()));
    assert_eq!(confirmed(&named, of("other", quiet(ALARM - MINUTE, ALARM)), of("other", quiet(ALARM - 1, ALARM))), (done, request));
}

#[test]
fn a_yes_after_the_time_of_the_alarm_turns_nothing_off_and_the_model_learns_why() {
    let then = quiet(ALARM - MINUTE, ALARM);
    let ringing = json!({"may_be_ringing": true});
    for (args, _) in both() {
        let named = with(&args, json!({"at": "2026-11-19T06:45", "at_day": "thu today"}));
        for (now, expected) in [
            // it rings, or only vibrates, or the user has turned it off by hand
            (rings(ALARM, FRIDAY), on_friday(ringing.clone())),
            (quiet(ALARM, FRIDAY), on_friday(ringing.clone())),
            (rings(ALARM + 5 * MINUTE, None), with(&ringing, json!({"reported": false}))),
            (quiet(ALARM + 5 * MINUTE, None), with(&ringing, json!({"reported": false}))),
            // the phone still names it as the next one
            (quiet(ALARM, ALARM), json!({"may_be_ringing": true, "next": "2026-11-19T06:45", "next_day": "thu today"})),
            // snoozed
            (quiet(ALARM + 3 * MINUTE, ALARM + 10 * MINUTE), json!({"may_be_ringing": true, "next": "2026-11-19T06:55", "next_day": "thu today"})),
            // still ahead, but turned off by hand: the next one is another one
            (quiet(ALARM - 1, FRIDAY), on_friday(json!({}))),
            (quiet(ALARM - 1, None), json!({"reported": false})),
            // something else rings by now
            (rings(ALARM - 1, ALARM), json!({"may_be_ringing": true, "next": "2026-11-19T06:45", "next_day": "thu today"})),
            // the next one belongs to another app by now
            (of("other", quiet(ALARM - 1, ALARM)), json!({"other_app": true, "next": "2026-11-19T06:45", "next_day": "thu today"})),
        ] {
            let expected = not_found(with(&named, expected));
            assert_eq!(confirmed(&args, then, now), (expected, vec![]), "{args}, {now:?}");
        }
    }
    // a time that is not the next alarm's: it has come, and the question had no day
    let expected = not_found(on_friday(json!({"time": "07:30", "may_be_ringing": true})));
    assert_eq!(confirmed(&json!({"time": "07:30"}), quiet(ALARM + 40 * MINUTE, FRIDAY), quiet(ALARM + 45 * MINUTE, FRIDAY)), (expected, vec![]));
}

/// Asked before 06:45 about the alarm of today, which the user then turns off by hand. The phone names another one, or tells no
/// longer whose it is, and the clock app would look for the one of tomorrow.
#[test]
fn a_named_alarm_that_the_phone_no_longer_names_is_not_turned_off() {
    let named = json!({"time": "06:45"});
    let at = json!({"time": "06:45", "at": "2026-11-19T06:45", "at_day": "thu today"});
    let now = ALARM - 5 * MINUTE;
    let (today_at_8, friday_at_7) = (ALARM + 75 * MINUTE, FRIDAY + 15 * MINUTE);
    let at_8 = json!({"next": "2026-11-19T08:00", "next_day": "thu today"});
    for (now, expected) in [
        (quiet(now, today_at_8), at_8.clone()),
        (quiet(now, friday_at_7), json!({"next": "2026-11-20T07:00", "next_day": "fri tomorrow"})),
        (of("other", quiet(now, today_at_8)), with(&at_8, json!({"other_app": true}))),
        (of("unknown", quiet(now, today_at_8)), with(&at_8, json!({"app_unknown": true}))),
        (quiet(now, FRIDAY), on_friday(json!({}))),
        (of("other", quiet(now, FRIDAY)), on_friday(json!({"other_app": true}))),
        (of("unknown", quiet(now, FRIDAY)), on_friday(json!({"app_unknown": true}))),
        (of("unknown", quiet(now, ALARM)), json!({"app_unknown": true, "next": "2026-11-19T06:45", "next_day": "thu today"})),
        (quiet(now, None), json!({"reported": false})),
    ] {
        assert_eq!(confirmed(&named, quiet(ALARM - 10 * MINUTE, ALARM), now), (not_found(with(&at, expected)), vec![]), "{now:?}");
    }
    // the other way round the same alarm is only known better by the yes: one that came before it is gone
    let nine = json!({"time": "09:00"});
    let sure = quiet(now, ALARM + 135 * MINUTE);
    let request = json!({"action": "dismiss_alarm", "hour": 9, "minute": 0});
    assert_eq!(confirmed(&nine, quiet(ALARM - 10 * MINUTE, ALARM), sure).1, vec![request]);
    // but then the phone names the one of tomorrow: today's is off, or there was none
    let tomorrow = quiet(now, ALARM + 135 * MINUTE + DAY);
    assert_eq!(confirmed(&nine, quiet(ALARM - 10 * MINUTE, ALARM), tomorrow).1, Vec::<Value>::new());
}

#[test]
fn an_alarm_that_rang_at_the_question_and_is_off_by_the_yes_does_not_take_the_next_one_with_it() {
    for (args, _) in both() {
        for (then, now, expected) in [
            (rings(ALARM + MINUTE, FRIDAY), quiet(ALARM + 2 * MINUTE, FRIDAY), on_friday(json!({"ringing_stopped": true}))),
            (rings(ALARM + MINUTE, None), quiet(ALARM + 2 * MINUTE, None), json!({"ringing_stopped": true, "reported": false})),
            (rings(ALARM + MINUTE, None), quiet(ALARM + 2 * MINUTE, FRIDAY), on_friday(json!({"ringing_stopped": true}))),
            // it still rings, but the next one is not the one of the question, which named none here
            (rings(ALARM + MINUTE, None), of("other", rings(ALARM + 2 * MINUTE, FRIDAY)), on_friday(json!({"may_be_ringing": true, "other_app": true}))),
            (rings(ALARM + MINUTE, FRIDAY), rings(ALARM + 2 * MINUTE, ALARM + 9 * MINUTE), json!({"may_be_ringing": true, "next": "2026-11-19T06:54", "next_day": "thu today"})),
        ] {
            // of a named time the question said "the next one at that time", and that is still true
            if args != json!({}) && then.next.is_none() && now.ringing {
                continue;
            }
            assert_eq!(confirmed(&args, then, now), (not_found(with(&args, expected)), vec![]), "{args}, {then:?}, {now:?}");
        }
    }
}

#[test]
fn without_any_alarm_of_the_phone_nobody_is_asked() {
    // the phone names none, which is not the same as none is set
    let none = quiet(ALARM - MINUTE, None);
    assert_eq!(refused(&json!({}), none), not_found(json!({"reported": false})));
    assert_eq!(refused(&json!({"time": "06:45"}), none), not_found(json!({"time": "06:45", "reported": false})));
}

#[test]
fn the_next_alarm_of_another_app_is_not_taken_for_the_one_of_the_clock_app() {
    let next = json!({"next": "2026-11-19T06:45", "next_day": "thu today"});
    let other = not_found(with(&next, json!({"other_app": true})));
    assert_eq!(refused(&json!({}), of("other", quiet(ALARM - MINUTE, ALARM))), other);
    assert_eq!(refused(&json!({}), of("unknown", quiet(ALARM - MINUTE, ALARM))), not_found(with(&next, json!({"app_unknown": true}))));
    // the time the user named is the one of the other app's alarm
    assert_eq!(refused(&json!({"time": "06:45"}), of("other", quiet(ALARM - MINUTE, ALARM))), with(&other, json!({"time": "06:45"})));
}

#[test]
fn an_answer_of_the_phone_that_cannot_be_read_counts_as_no_alarm() {
    for answer in ["", "{}", "[]", "[1]", "null", r#"{"next": "bald", "ringing": true}"#, r#"{"next_app": "clock"}"#] {
        let (core, fake) = asked("alarm_dismiss", json!({}), vec![]);
        fake.0.lock().unwrap().alarm_state = Some(answer);
        assert_eq!(turn(&core, "Schalte den Wecker aus")["kind"], "answer", "{answer}");
        assert_eq!(told(&fake), not_found(json!({"reported": false})), "{answer}");
    }
    // whose it is, is missing: not known
    let (core, fake) = asked("alarm_dismiss", json!({}), vec![]);
    fake.0.lock().unwrap().alarm_state = Some(r#"{"next": 1795067100000}"#);
    turn(&core, "Schalte den Wecker aus");
    assert_eq!(told(&fake)["app_unknown"], true, "{}", told(&fake));
}

/// Up to Android 11 a running timer of Iris counts as the phone's next alarm, and what comes after it nobody learns.
const HIDDEN: &str = r#"{"next": null, "next_app": "unknown", "hidden": true, "ringing": false}"#;
const HIDDEN_RINGING: &str = r#"{"next": null, "next_app": "unknown", "hidden": true, "ringing": true}"#;

#[test]
fn an_own_timer_that_hides_the_next_alarm_is_not_taken_for_no_alarm() {
    let hidden = json!({"reported": false, "hidden_by_timer": true});
    for (tool, more) in [("alarm_next", json!({"ok": true})), ("alarm_show", json!({"ok": true, "opened": "clock_app"})), ("alarm_dismiss", not_found(json!({})))] {
        let (core, fake) = asked(tool, json!({}), vec![]);
        fake.0.lock().unwrap().alarm_state = Some(HIDDEN);
        assert_eq!(turn(&core, "Was ist mit dem Wecker?")["kind"], "answer", "{tool}");
        assert_eq!(told(&fake), with(&more, hidden.clone()), "{tool}");
        assert!(fake.0.lock().unwrap().device.is_empty(), "{tool}");
    }
}

#[test]
fn behind_an_own_timer_a_named_time_and_a_ringing_alarm_can_still_be_turned_off() {
    for (args, state, question) in [
        // whether it rings today, nobody knows, as with any time that is not the next alarm's
        (json!({"time": "06:45"}), HIDDEN, json!({"time": "06:45"})),
        (json!({}), HIDDEN_RINGING, json!({"ringing": true, "hidden_by_timer": true})),
        (json!({"time": "06:45"}), HIDDEN_RINGING, json!({"time": "06:45", "ringing": true})),
    ] {
        let (core, fake) = asked("alarm_dismiss", args.clone(), vec![]);
        fake.0.lock().unwrap().alarm_state = Some(state);
        assert_eq!(turn(&core, "Schalte den Wecker aus")["args"], question, "{args} {state}");
        yes(&core);
        assert_eq!(told(&fake)["ok"], true, "{args} {state}");
        assert_eq!(fake.0.lock().unwrap().device.len(), 1, "{args} {state}");
    }
}

/// The alarm of the question is no longer named because a timer of Iris was started: whether it is still set, nobody knows.
#[test]
fn a_timer_started_between_the_question_and_the_yes_hides_the_alarm() {
    for (args, _) in both() {
        let (core, fake) = asked("alarm_dismiss", args.clone(), vec![]);
        set(&fake, quiet(ALARM - 10 * MINUTE, ALARM));
        turn(&core, "Schalte den Wecker aus");
        fake.0.lock().unwrap().alarm_state = Some(HIDDEN);
        yes(&core);
        let result = json!({"at": "2026-11-19T06:45", "at_day": "thu today", "reported": false, "hidden_by_timer": true});
        assert_eq!(told(&fake), not_found(with(&args, result)), "{args}");
        assert!(fake.0.lock().unwrap().device.is_empty(), "{args}");
    }
}
