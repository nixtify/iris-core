//! What a language model learns when the phone will not ring for a timer or a reminder, or not on time. One test per
//! case, against the real engine; the offline sentences are in `specs/ringing.spec`. The titles are invented; now is
//! Wednesday, 2026-11-18, 14:00 in Berlin.

use iris_cli::Session;
use iris_core::{Reply, ReplyKind};
use jiff::Zoned;
use serde_json::{json, Value};

/// The ways a phone does not ring, with what the model learns of an entry that is kept.
fn silent() -> [(&'static str, Value); 2] {
    [("denied", json!({"will_ring": false, "permission": "own_notifications"})), ("failed", json!({"will_ring": false}))]
}

fn session() -> Session {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    Session::new(now.timestamp().as_millisecond(), "Europe/Berlin", "de")
}

/// "denied", "failed", "late" or "" (rings on time), from now on.
fn ring(s: &Session, mode: &str) {
    s.host.0.lock().unwrap().ring_mode = mode.into();
}

fn reply(s: &mut Session, action: &str, args: Value) -> Reply {
    s.engine.execute(action, args.as_object().unwrap(), "de", true)
}

fn call(s: &mut Session, action: &str, args: Value) -> Value {
    reply(s, action, args).tool_result()
}

/// A reminder for tomorrow, 16:00.
fn reminder(s: &mut Session, title: &str) -> Value {
    call(s, "reminder.create", json!({"title": title, "at_ms": at(s, 26)}))
}

/// `hours` from now, as the registry resolves a date and a time.
fn at(s: &Session, hours: i64) -> i64 {
    s.host.0.lock().unwrap().now_ms + hours * 3_600_000
}

/// `fields` and those of `more` in one object.
fn plus(mut fields: Value, more: &Value) -> Value {
    fields.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    fields
}

#[test]
fn a_timer_that_cannot_ring_is_not_set_and_leaves_nothing_behind() {
    for (mode, want) in [("denied", json!({"ok": false, "error": "denied", "permission": "own_notifications"})), ("failed", json!({"ok": false, "error": "failed"}))] {
        let mut s = session();
        ring(&s, mode);
        let refused = reply(&mut s, "timer.set", json!({"seconds": 600, "label": "Tee"}));
        assert_eq!(refused.tool_result(), want, "{mode}");
        assert_eq!((refused.kind, refused.card), (ReplyKind::Failed, None), "{mode}");
        assert!(s.store.all(None).is_empty(), "{mode}: no timer is stored");
        assert_eq!(call(&mut s, "entry.undo", json!({})), json!({"ok": false, "error": "nothing_to_undo"}), "{mode}");
    }
}

#[test]
fn a_running_timer_keeps_its_change_although_it_will_not_ring() {
    for (mode, facts) in silent() {
        let mut s = session();
        call(&mut s, "timer.set", json!({"seconds": 600}));
        ring(&s, mode);
        let extended = json!({"ok": true, "left_seconds": 900, "ends_at": "2026-11-18T14:15", "added_seconds": 300});
        assert_eq!(call(&mut s, "timer.extend", json!({"seconds": 300})), plus(extended, &facts), "{mode}");
        assert_eq!(call(&mut s, "timer.pause", json!({})), plus(json!({"ok": true, "left_seconds": 900, "paused": true}), &facts), "{mode}");
        // nothing was planned: nothing to report
        assert_eq!(call(&mut s, "timer.pause", json!({})), json!({"ok": true, "left_seconds": 900, "paused": true, "changed": false}), "{mode}");
        assert_eq!(call(&mut s, "timer.resume", json!({})), plus(json!({"ok": true, "left_seconds": 900, "ends_at": "2026-11-18T14:15"}), &facts), "{mode}");
        assert_eq!(s.store.all(None)[0].left_ms(at(&s, 0)), 900_000, "{mode}: the change is stored");
    }
}

#[test]
fn a_reminder_is_kept_with_every_change_although_it_will_not_ring() {
    for (mode, facts) in silent() {
        let mut s = session();
        ring(&s, mode);
        assert_eq!(reminder(&mut s, "Oma"), plus(json!({"ok": true, "title": "Oma", "at": "2026-11-19T16:00"}), &facts), "{mode}");
        let later = at(&s, 27);
        let moved = json!({"ok": true, "title": "Oma", "at": "2026-11-19T17:00", "was": "2026-11-19T16:00"});
        assert_eq!(call(&mut s, "reminder.move", json!({"title": "Oma", "at_ms": later})), plus(moved, &facts), "{mode}");
        let renamed = json!({"ok": true, "title": "Oma anrufen", "at": "2026-11-19T17:00", "was": "Oma"});
        assert_eq!(call(&mut s, "reminder.rename", json!({"title": "Oma", "new_title": "Oma anrufen"})), plus(renamed, &facts), "{mode}");
        let snoozed = json!({"ok": true, "title": "Oma anrufen", "at": "2026-11-18T14:15", "seconds": 900});
        assert_eq!(call(&mut s, "reminder.snooze", json!({"seconds": 900})), plus(snoozed, &facts), "{mode}");
        let kept = s.store.all(None);
        assert_eq!((kept.len(), kept[0].pending, kept[0].title.as_str()), (1, true, "Oma anrufen"), "{mode}: open, so the app plans it again");
    }
}

#[test]
fn a_reminder_iris_keeps_for_another_app_says_both() {
    let mut s = session();
    ring(&s, "denied");
    {
        let mut host = s.host.0.lock().unwrap();
        host.settings.insert("reminder.destination".into(), "calendar".into());
        host.calendar_down = true;
    }
    let want = json!({"ok": true, "title": "Oma", "at": "2026-11-19T16:00", "unreachable": "calendar", "saved_in": "iris", "will_ring": false, "permission": "own_notifications"});
    assert_eq!(reminder(&mut s, "Oma"), want);
}

#[test]
fn a_reminder_in_another_app_does_not_need_iris_to_ring() {
    let mut s = session();
    ring(&s, "denied");
    s.host.0.lock().unwrap().settings.insert("reminder.destination".into(), "calendar".into());
    assert_eq!(reminder(&mut s, "Oma"), json!({"ok": true, "title": "Oma", "at": "2026-11-19T16:00", "calendar": "Calendar"}));
}

#[test]
fn undo_brings_an_entry_back_and_says_that_it_will_not_ring() {
    for (mode, facts) in silent() {
        let mut s = session();
        reminder(&mut s, "Oma");
        call(&mut s, "reminder.delete", json!({"title": "Oma"}));
        ring(&s, mode);
        let oma = plus(json!({"kind": "reminder", "title": "Oma", "was": "deleted"}), &facts);
        assert_eq!(call(&mut s, "entry.undo", json!({})), json!({"ok": true, "undone": [oma]}), "{mode}");
        assert_eq!(s.store.all(None).len(), 1, "{mode}: it is back");
        // taking back what was made plans nothing
        ring(&s, "");
        call(&mut s, "timer.set", json!({"seconds": 600, "label": "Tee"}));
        ring(&s, mode);
        assert_eq!(call(&mut s, "entry.undo", json!({})), json!({"ok": true, "undone": [{"kind": "timer", "title": "Tee", "was": "created"}]}), "{mode}");
    }
}

#[test]
fn without_exact_alarms_what_is_planned_may_ring_late() {
    let mut s = session();
    ring(&s, "late");
    let late = json!({"may_ring_late": true});
    assert_eq!(call(&mut s, "timer.set", json!({"seconds": 600})), plus(json!({"ok": true, "seconds": 600, "ends_at": "2026-11-18T14:10"}), &late));
    // a paused timer has no alarm that could be late
    assert_eq!(call(&mut s, "timer.pause", json!({})), json!({"ok": true, "left_seconds": 600, "paused": true}));
    assert_eq!(call(&mut s, "timer.resume", json!({})), plus(json!({"ok": true, "left_seconds": 600, "ends_at": "2026-11-18T14:10"}), &late));
    assert_eq!(reminder(&mut s, "Oma"), plus(json!({"ok": true, "title": "Oma", "at": "2026-11-19T16:00"}), &late));
    call(&mut s, "reminder.delete", json!({"title": "Oma"}));
    assert_eq!(call(&mut s, "entry.undo", json!({})), json!({"ok": true, "undone": [plus(json!({"kind": "reminder", "title": "Oma", "was": "deleted"}), &late)]}));
}

#[test]
fn a_series_stays_open_when_the_next_alarm_is_refused() {
    let mut s = session();
    let first = at(&s, 1);
    call(&mut s, "reminder.create", json!({"title": "Tabletten", "at_ms": first, "repeat": "daily"}));
    let id = s.store.all(None)[0].id.clone();
    s.host.0.lock().unwrap().now_ms = first;
    ring(&s, "denied");
    s.engine.fired(&id);
    let entry = s.store.get(&id).unwrap();
    assert_eq!((entry.pending, entry.due_at), (true, Some(first + 24 * 3_600_000)));
}
