//! What a language model gets back from the core's own actions: the facts of what happened (lengths, times, titles) or
//! a code with what is needed to ask the user, never the brain's sentence. One test per skill, success and failure,
//! against the real engine. The sentences and names are invented; now is Wednesday, 2026-11-18, 14:00 in Berlin.

use iris_cli::Session;
use iris_core::actions::registry;
use iris_core::{ExternalList, Notice, NowPlaying};
use jiff::Zoned;
use serde_json::{json, Value};

fn session() -> Session {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    Session::new(now.timestamp().as_millisecond(), "Europe/Berlin", "de")
}

/// Calls `action` as the tool loop does, checked and confirmed, and returns what the model gets.
fn call(s: &mut Session, action: &str, args: Value) -> Value {
    result(s, action, args, true)
}

fn result(s: &mut Session, action: &str, mut args: Value, confirmed: bool) -> Value {
    args["type"] = json!(action);
    let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
    let now = jiff::Timestamp::from_millisecond(s.host.0.lock().unwrap().now_ms).unwrap().in_tz("Europe/Berlin").unwrap();
    let checked = registry().check(&args, &all, &now).unwrap_or_else(|e| panic!("not valid: {args}: {e:?}"));
    let lang = s.lang.clone();
    let reply = s.engine.execute(&checked.id, &checked.args, &lang, confirmed);
    if confirmed {
        assert!(!s.engine.has_question(), "{action} asked although the user said yes");
    }
    s.engine.cancel_question();
    let mut result = reply.tool_result();
    assert!(!result.to_string().contains(&reply.text), "{action} hands the sentence over: {result}");
    drop_ids(&mut result);
    result
}

/// Takes the `id` out of every choice, once it is sure that each has one: which it is and that it picks that choice is
/// tested in `choices.rs`.
fn drop_ids(result: &mut Value) {
    if result["ok"] == false {
        for list in ["choices", "timers", "reminders"] {
            for choice in result.get_mut(list).and_then(Value::as_array_mut).into_iter().flatten() {
                let id = choice.as_object_mut().and_then(|c| c.remove("id"));
                assert!(id.as_ref().and_then(Value::as_str).is_some_and(|id| id.len() >= 4), "{list}: a choice without id: {choice}");
            }
        }
    }
}

fn later(s: &Session, minutes: i64) {
    s.host.0.lock().unwrap().now_ms += minutes * 60_000;
}

#[test]
fn a_timer_reports_its_length_its_end_and_what_is_left() {
    let mut s = session();
    assert_eq!(call(&mut s, "timer.show", json!({})), json!({"ok": true, "timers": []}));
    assert_eq!(call(&mut s, "timer.cancel", json!({})), json!({"ok": false, "error": "not_found", "timers": []}));
    // without a name there is none to report: "Timer" is only what the app shows
    assert_eq!(call(&mut s, "timer.set", json!({"seconds": 600})), json!({"ok": true, "seconds": 600, "ends_at": "2026-11-18T14:10"}));
    later(&s, 4);
    assert_eq!(call(&mut s, "timer.pause", json!({})), json!({"ok": true, "left_seconds": 360, "paused": true}));
    assert_eq!(call(&mut s, "timer.pause", json!({})), json!({"ok": true, "left_seconds": 360, "paused": true, "changed": false}));
    later(&s, 1);
    assert_eq!(call(&mut s, "timer.resume", json!({})), json!({"ok": true, "left_seconds": 360, "ends_at": "2026-11-18T14:11"}));
    assert_eq!(call(&mut s, "timer.resume", json!({})), json!({"ok": true, "left_seconds": 360, "ends_at": "2026-11-18T14:11", "changed": false}));
    assert_eq!(call(&mut s, "timer.extend", json!({"seconds": 300})), json!({"ok": true, "left_seconds": 660, "ends_at": "2026-11-18T14:16", "added_seconds": 300}));
    // over midnight the date says which day
    assert_eq!(call(&mut s, "timer.set", json!({"seconds": 43_200, "label": "teig"})), json!({"ok": true, "label": "Teig", "seconds": 43_200, "ends_at": "2026-11-19T02:05"}));
    let (plain, dough) = (json!({"left_seconds": 660, "ends_at": "2026-11-18T14:16"}), json!({"label": "Teig", "left_seconds": 43_200, "ends_at": "2026-11-19T02:05"}));
    assert_eq!(call(&mut s, "timer.show", json!({})), json!({"ok": true, "timers": [plain, dough]}));
    assert_eq!(call(&mut s, "timer.show", json!({"label": "Teig"})), json!({"ok": true, "timers": [dough]}));
    // which one is not clear, or there is none of that name: the model learns which timers there are
    for action in ["timer.cancel", "timer.pause"] {
        assert_eq!(call(&mut s, action, json!({})), json!({"ok": false, "error": "ambiguous", "choices": [plain, dough]}), "{action}");
    }
    for action in ["timer.show", "timer.cancel", "timer.resume"] {
        assert_eq!(call(&mut s, action, json!({"label": "Eier"})), json!({"ok": false, "error": "not_found", "timers": [plain, dough]}), "{action}");
    }
    assert_eq!(call(&mut s, "timer.cancel", json!({"all": true})), json!({"ok": true, "cancelled": [plain, dough]}));
}

#[test]
fn an_alarm_reports_when_it_rings_and_whether_the_clock_app_confirmed_it() {
    let mut s = session();
    assert_eq!(call(&mut s, "alarm.next", json!({})), json!({"ok": true}));
    assert_eq!(call(&mut s, "alarm.set", json!({"time": "07:05"})), json!({"ok": true, "at": "2026-11-19T07:05", "confirmed": true}));
    assert_eq!(call(&mut s, "alarm.next", json!({})), json!({"ok": true, "next": "2026-11-19T07:05"}));
    assert_eq!(call(&mut s, "alarm.show", json!({})), json!({"ok": true, "opened": "clock_app", "next": "2026-11-19T07:05"}));
    s.host.0.lock().unwrap().alarms_unconfirmed = true;
    assert_eq!(call(&mut s, "alarm.set", json!({"time": "06:30", "repeat": "weekdays"})), json!({"ok": true, "time": "06:30", "repeat": "weekdays", "confirmed": false}));
    assert_eq!(call(&mut s, "alarm.set", json!({"time": "09:00", "date": "2026-11-21", "repeat": "weekly"})), json!({"ok": true, "time": "09:00", "repeat": "weekly", "days": ["sat"], "confirmed": false}));
    assert_eq!(call(&mut s, "alarm.set", json!({"time": "05:30", "days": ["mon", "wed"]})), json!({"ok": true, "time": "05:30", "repeat": "weekly", "days": ["mon", "wed"], "confirmed": false}));
    assert_eq!(
        call(&mut s, "alarm.set", json!({"time": "07:00", "date": "2026-12-07", "days": ["mon"]})),
        json!({"ok": false, "error": "no_start_day", "would_ring": "2026-11-23T07:00"})
    );
    assert_eq!(
        call(&mut s, "alarm.set", json!({"time": "15:40", "date": "2026-11-19"})),
        json!({"ok": false, "error": "only_next_time", "at": "2026-11-19T15:40", "would_ring": "2026-11-18T15:40"})
    );
    assert_eq!(call(&mut s, "alarm.dismiss", json!({"time": "07:05"})), json!({"ok": true, "time": "07:05", "confirmed": false}));
    assert_eq!(call(&mut s, "alarm.dismiss", json!({})), json!({"ok": true, "confirmed": false}));
    assert_eq!(result(&mut s, "alarm.dismiss", json!({"time": "07:05"}), false), json!({"ok": false, "error": "needs_confirmation", "time": "07:05"}));
    s.host.0.lock().unwrap().device_mode = "missing".into();
    assert_eq!(call(&mut s, "alarm.dismiss", json!({})), json!({"ok": false, "error": "unavailable"}));
}

#[test]
fn a_reminder_reports_its_title_its_time_and_its_repetition() {
    let mut s = session();
    assert_eq!(call(&mut s, "reminder.show", json!({})), json!({"ok": true, "reminders": []}));
    assert_eq!(call(&mut s, "reminder.snooze", json!({})), json!({"ok": false, "error": "not_found"}));
    let dentist = json!({"title": "Zahnarzt", "at": "2026-11-20T09:00"});
    assert_eq!(call(&mut s, "reminder.create", json!({"title": "Zahnarzt", "date": "2026-11-20", "time": "09:00"})), json!({"ok": true, "title": "Zahnarzt", "at": "2026-11-20T09:00"}));
    call(&mut s, "reminder.create", json!({"title": "Zahnarzt Rechnung", "date": "2026-11-23", "time": "10:00", "repeat": "daily"}));
    let sport = call(&mut s, "reminder.create", json!({"title": "Sport", "date": "2026-11-19", "time": "18:00", "days": ["thu", "mon"]}));
    assert_eq!(sport, json!({"ok": true, "title": "Sport", "at": "2026-11-19T18:00", "days": ["mon", "thu"]}));
    let bill = json!({"title": "Zahnarzt Rechnung", "at": "2026-11-23T10:00", "repeat": "daily"});
    assert_eq!(call(&mut s, "reminder.show", json!({})), json!({"ok": true, "reminders": [{"title": "Sport", "at": "2026-11-19T18:00", "days": ["mon", "thu"]}, dentist, bill]}));
    // a part of two titles: both are offered; a title that is one of them exactly is that one
    assert_eq!(call(&mut s, "reminder.delete", json!({"title": "zahn"})), json!({"ok": false, "error": "ambiguous", "choices": [dentist, bill]}));
    assert_eq!(call(&mut s, "reminder.delete", json!({"title": "Oma"})), json!({"ok": false, "error": "not_found", "reminders": [{"title": "Sport", "at": "2026-11-19T18:00", "days": ["mon", "thu"]}, dentist, bill]}));
    assert_eq!(
        call(&mut s, "reminder.move", json!({"title": "Zahnarzt", "date": "2026-11-20", "time": "11:30"})),
        json!({"ok": true, "title": "Zahnarzt", "at": "2026-11-20T11:30", "was": "2026-11-20T09:00"})
    );
    assert_eq!(
        call(&mut s, "reminder.rename", json!({"title": "Zahnarzt", "new_title": "Zahnarzt am Markt"})),
        json!({"ok": true, "title": "Zahnarzt am Markt", "at": "2026-11-20T11:30", "was": "Zahnarzt"})
    );
    assert_eq!(call(&mut s, "reminder.snooze", json!({"seconds": 900})), json!({"ok": true, "title": "Zahnarzt am Markt", "at": "2026-11-18T14:15", "seconds": 900}));
    assert_eq!(call(&mut s, "reminder.delete", json!({"title": "Sport"})), json!({"ok": true, "title": "Sport", "at": "2026-11-19T18:00", "days": ["mon", "thu"]}));
    assert_eq!(call(&mut s, "reminder.clear", json!({})), json!({"ok": true, "deleted": 2}));
    assert_eq!(call(&mut s, "reminder.clear", json!({})), json!({"ok": true, "deleted": 0}));
}

#[test]
fn a_reminder_kept_elsewhere_says_where_it_went() {
    let create = |destination: &str, tasks_down: bool, calendar_down: bool| {
        let mut s = session();
        {
            let mut host = s.host.0.lock().unwrap();
            host.settings.insert("reminder.destination".into(), destination.into());
            host.lists = vec![ExternalList { id: "1".into(), name: "Privat".into() }];
            (host.tasks_down, host.calendar_down) = (tasks_down, calendar_down);
        }
        let mut r = call(&mut s, "reminder.create", json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"}));
        let fields = r.as_object_mut().unwrap();
        assert_eq!((fields.remove("ok"), fields.remove("title"), fields.remove("at")), (Some(json!(true)), Some(json!("Oma")), Some(json!("2026-11-19T16:00"))));
        r
    };
    assert_eq!(create("tasks", false, false), json!({"list": "Privat"}));
    assert_eq!(create("calendar", false, false), json!({"calendar": "Calendar"}));
    assert_eq!(create("both", false, false), json!({"list": "Privat", "calendar": "Calendar"}));
    // the app cannot be reached: Iris keeps the reminder herself and says which app it was
    assert_eq!(create("tasks", true, false), json!({"unreachable": "tasks", "saved_in": "iris"}));
    assert_eq!(create("calendar", false, true), json!({"unreachable": "calendar", "saved_in": "iris"}));
    assert_eq!(create("both", false, true), json!({"list": "Privat", "unreachable": "calendar", "saved_in": "iris"}));
}

#[test]
fn what_another_app_did_not_confirm_is_said_so() {
    let unsure = || {
        let s = session();
        let mut host = s.host.0.lock().unwrap();
        host.lists = vec![ExternalList { id: "1".into(), name: "Privat".into() }];
        (host.tasks_unconfirmed, host.calendar_unconfirmed) = (true, true);
        drop(host);
        s
    };
    for (action, args, app) in [
        ("task.create", json!({"title": "Referat"}), "tasks"),
        ("calendar.event", json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"}), "calendar"),
    ] {
        assert_eq!(call(&mut unsure(), action, args), json!({"ok": false, "error": "failed", "unconfirmed": app}), "{action}");
    }
    for (destination, app) in [("tasks", "tasks"), ("calendar", "calendar"), ("both", "tasks")] {
        let mut s = unsure();
        s.host.0.lock().unwrap().settings.insert("reminder.destination".into(), destination.into());
        let r = call(&mut s, "reminder.create", json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"}));
        assert_eq!(r, json!({"ok": true, "title": "Oma", "at": "2026-11-19T16:00", "unconfirmed": app, "saved_in": "iris"}), "{destination}");
    }
}

#[test]
fn a_task_and_a_calendar_entry_report_what_was_written() {
    let mut s = session();
    s.host.0.lock().unwrap().lists = vec![ExternalList { id: "1".into(), name: "Schule".into() }];
    assert_eq!(call(&mut s, "task.create", json!({"title": "Referat", "date": "2026-11-20"})), json!({"ok": true, "title": "Referat", "date": "2026-11-20", "list": "Schule"}));
    assert_eq!(call(&mut s, "task.create", json!({"title": "Referat"})), json!({"ok": true, "title": "Referat", "list": "Schule"}));
    let event = json!({"title": "Zähne putzen", "date": "2026-11-20", "time": "09:00"});
    assert_eq!(result(&mut s, "calendar.event", event.clone(), false), json!({"ok": false, "error": "needs_confirmation", "title": "Zähne putzen", "at": "2026-11-20T09:00", "minutes": 30}));
    assert_eq!(call(&mut s, "calendar.event", event.clone()), json!({"ok": true, "title": "Zähne putzen", "at": "2026-11-20T09:00", "minutes": 30, "calendar": "Calendar"}));
    {
        let mut host = s.host.0.lock().unwrap();
        (host.tasks_down, host.calendar_down) = (true, true);
    }
    assert_eq!(call(&mut s, "task.create", json!({"title": "Referat"})), json!({"ok": false, "error": "unavailable"}));
    assert_eq!(call(&mut s, "calendar.event", event), json!({"ok": false, "error": "unavailable"}));
}

#[test]
fn the_clock_the_stopwatch_and_conversions_report_values() {
    let mut s = session();
    assert_eq!(call(&mut s, "clock.time", json!({})), json!({"ok": true, "time": "14:00"}));
    assert_eq!(call(&mut s, "clock.date", json!({})), json!({"ok": true, "date": "2026-11-18", "weekday": "wed"}));
    assert_eq!(call(&mut s, "stopwatch.start", json!({})), json!({"ok": true, "seconds": 0, "running": true}));
    later(&s, 2);
    assert_eq!(call(&mut s, "stopwatch.show", json!({})), json!({"ok": true, "seconds": 120, "running": true}));
    assert_eq!(call(&mut s, "stopwatch.stop", json!({})), json!({"ok": true, "seconds": 120, "running": false}));
    assert_eq!(call(&mut s, "stopwatch.reset", json!({})), json!({"ok": true, "seconds": 0, "running": false}));
    let convert = |s: &mut Session, from: &str, to: &str| call(s, "convert.units", json!({"value": 5, "from": from, "to": to}));
    assert_eq!(convert(&mut s, "Meilen", "Kilometer"), json!({"ok": true, "value": 5.0, "from": "Meilen", "result": 8.04672, "to": "Kilometer"}));
    assert_eq!(convert(&mut s, "Meilen", "Gramm"), json!({"ok": false, "error": "incompatible_units", "from": "meilen", "to": "gramm"}));
    assert_eq!(convert(&mut s, "Zork", "Gramm"), json!({"ok": false, "error": "unknown_unit", "units": ["zork"]}));
}

#[test]
fn the_phones_settings_report_how_they_are_now() {
    let mut s = session();
    assert_eq!(call(&mut s, "device.volume", json!({"change": "up"})), json!({"ok": true, "volume": "media", "change": "up", "percent": 60}));
    assert_eq!(call(&mut s, "device.volume", json!({"change": "set", "percent": 30, "ring": true})), json!({"ok": true, "volume": "ring", "change": "set", "percent": 30}));
    assert_eq!(call(&mut s, "device.volume", json!({"change": "set"})), json!({"ok": false, "error": "missing_field", "field": "percent"}));
    assert_eq!(call(&mut s, "device.brightness", json!({"change": "auto"})), json!({"ok": true, "change": "auto"}));
    assert_eq!(call(&mut s, "device.sound_mode", json!({"mode": "vibrate"})), json!({"ok": true, "mode": "vibrate"}));
    assert_eq!(call(&mut s, "device.dnd", json!({"on": true})), json!({"ok": true, "on": true}));
    assert_eq!(call(&mut s, "search.web", json!({"query": "Kürbissuppe"})), json!({"ok": true, "query": "Kürbissuppe", "opened": "browser"}));
    for (mode, code) in [("missing", "unavailable"), ("failed", "failed")] {
        s.host.0.lock().unwrap().device_mode = mode.into();
        assert_eq!(call(&mut s, "device.dnd", json!({"on": true})), json!({"ok": false, "error": code}));
        assert_eq!(call(&mut s, "search.web", json!({"query": "Kürbissuppe"})), json!({"ok": false, "error": code}));
    }
    s.host.0.lock().unwrap().device_mode = "denied".into();
    assert_eq!(call(&mut s, "device.dnd", json!({"on": true})), json!({"ok": false, "error": "denied", "permission": "do_not_disturb", "opened": "permission_screen"}));
    assert_eq!(call(&mut s, "device.brightness", json!({"change": "up"})), json!({"ok": false, "error": "denied", "permission": "system_settings", "opened": "permission_screen"}));
    assert_eq!(call(&mut s, "notification.read", json!({})), json!({"ok": false, "error": "denied", "permission": "notifications"}));
}

#[test]
fn what_plays_and_what_others_wrote_comes_as_fields() {
    let mut s = session();
    assert_eq!(call(&mut s, "music.playing", json!({})), json!({"ok": false, "error": "unavailable", "may_need_permission": "notifications"}));
    s.host.0.lock().unwrap().playing = Some(None);
    assert_eq!(call(&mut s, "music.playing", json!({})), json!({"ok": false, "error": "no_title"}));
    s.host.0.lock().unwrap().playing = Some(Some(NowPlaying { title: "Kilometer 42".into(), artist: "Die Beispiele".into() }));
    assert_eq!(call(&mut s, "music.playing", json!({})), json!({"ok": true, "title": "Kilometer 42", "artist": "Die Beispiele"}));

    assert_eq!(call(&mut s, "notification.read", json!({})), json!({"ok": true, "notifications": []}));
    assert_eq!(call(&mut s, "notification.reply", json!({"message": "Ja."})), json!({"ok": false, "error": "not_found"}));
    let notice = |key: &str, title: &str| Notice { key: key.into(), app: "Messenger".into(), title: title.into(), text: "Kommst du?".into(), can_reply: true };
    s.host.0.lock().unwrap().notices = vec![notice("1", "Sam"), notice("2", "")];
    assert_eq!(call(&mut s, "notification.read", json!({})), json!({"ok": true, "notifications": [{"from": "Sam", "text": "Kommst du?"}, {"from": "Messenger", "text": "Kommst du?"}]}));
    assert_eq!(call(&mut s, "notification.reply", json!({"message": "Ja."})), json!({"ok": false, "error": "ambiguous", "choices": [{"from": "Sam", "app": "Messenger"}, {"from": "Messenger", "app": "Messenger"}]}));
    assert_eq!(result(&mut s, "notification.reply", json!({"message": "Ja.", "from": "Sam"}), false), json!({"ok": false, "error": "needs_confirmation", "to": "Sam"}));
    assert_eq!(call(&mut s, "notification.reply", json!({"message": "Ja.", "from": "Sam"})), json!({"ok": true, "to": "Sam", "confirmed": false}));
    s.host.0.lock().unwrap().notices = (0..12).map(|i| notice(&i.to_string(), "Sam")).collect();
    let read = call(&mut s, "notification.read", json!({}));
    assert_eq!((read["notifications"].as_array().unwrap().len(), &read["more"]), (10, &json!(2)));
}

#[test]
fn taking_a_change_back_names_what_it_was() {
    let mut s = session();
    assert_eq!(call(&mut s, "entry.undo", json!({})), json!({"ok": false, "error": "nothing_to_undo"}));
    call(&mut s, "timer.set", json!({"seconds": 600, "label": "Tee"}));
    assert_eq!(call(&mut s, "entry.undo", json!({})), json!({"ok": true, "undone": [{"kind": "timer", "title": "Tee", "was": "created"}]}));
    call(&mut s, "reminder.create", json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"}));
    call(&mut s, "reminder.rename", json!({"title": "Oma", "new_title": "Oma anrufen"}));
    assert_eq!(call(&mut s, "entry.undo", json!({})), json!({"ok": true, "undone": [{"kind": "reminder", "title": "Oma", "was": "changed"}]}));
    call(&mut s, "reminder.delete", json!({"title": "Oma"}));
    assert_eq!(call(&mut s, "entry.undo", json!({})), json!({"ok": true, "undone": [{"kind": "reminder", "title": "Oma", "was": "deleted"}]}));
    call(&mut s, "device.dnd", json!({"on": true}));
    assert_eq!(call(&mut s, "entry.undo", json!({})), json!({"ok": true, "undone": [], "phone_settings": true}));
    // a long list is one change: ten entries are named, the others counted
    let items: Vec<String> = (1..=12).map(|i| format!("Ding {i}")).collect();
    s.engine.execute("list.add", json!({"list": "Einkauf", "items": items}).as_object().unwrap(), "de", true);
    let undone = call(&mut s, "entry.undo", json!({}));
    assert_eq!((undone["undone"].as_array().unwrap().len(), &undone["undone"][0], &undone["more"]), (10, &json!({"kind": "list_item", "title": "Ding 1", "was": "created"}), &json!(2)));
}

#[test]
fn english_requests_get_the_same_shape() {
    let mut s = session();
    s.lang = "en".into();
    assert_eq!(call(&mut s, "timer.set", json!({"seconds": 90, "label": "Pasta"})), json!({"ok": true, "label": "Pasta", "seconds": 90, "ends_at": "2026-11-18T14:01"}));
    assert_eq!(call(&mut s, "clock.date", json!({})), json!({"ok": true, "date": "2026-11-18", "weekday": "wed"}));
}
