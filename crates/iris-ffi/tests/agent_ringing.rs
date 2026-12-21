//! A timer or reminder the phone will not ring for, across the boundary: what the model and the app get when
//! `Phone::schedule` answers false, and which reason `has_capability` gives
//! (`ring_timer`, `ring_reminder`). The sentences are invented.

mod common;

use common::*;
use serde_json::{json, Value};

/// Lets the model call `tool` on a phone that lacks `missing` (and plans no alert if `refuses`). Returns what the turn
/// reports and what the phone has stored afterwards.
fn turn(tool: &str, args: Value, refuses: bool, missing: &[&'static str]) -> (Value, Vec<Value>) {
    let (core, fake) = setup(vec![(200, calls(&[(tool, args)])), (200, text("Verstanden."))]);
    {
        let mut world = fake.0.lock().unwrap();
        (world.refuses_alerts, world.missing) = (refuses, missing.to_vec());
    }
    let request = json!({
        "text": "Timer für 10 Minuten", "lang": "de", "online": true,
        "settings": {"mode": "only_ai", "tier": "auto", "models": {"standard": {"provider": {"kind": "open_router"}, "model": "std", "private": false}}},
    });
    let result: Value = serde_json::from_str(&core.agent_turn(request.to_string())).unwrap();
    assert_eq!(result["kind"], "answer", "{result}");
    let entries = fake.0.lock().unwrap().entries.clone();
    (result, entries)
}

#[test]
fn a_timer_is_refused_with_the_reason_the_phone_gives() {
    let timer = || json!({"seconds": 600});
    let (r, entries) = turn("timer_set", timer(), true, &["ring_timer"]);
    assert_eq!(r["done"][0]["result"], json!({"ok": false, "error": "denied", "permission": "own_notifications"}));
    assert_eq!((r["replies"].as_array().unwrap().len(), entries.len()), (0, 0), "no card and no timer");
    // the permission is there: something else went wrong. An app that does not know the name answers the same
    let (r, entries) = turn("timer_set", timer(), true, &[]);
    assert_eq!(r["done"][0]["result"], json!({"ok": false, "error": "failed"}));
    assert_eq!((r["replies"].as_array().unwrap().len(), entries.len()), (0, 0));
}

#[test]
fn a_planned_timer_is_not_questioned() {
    // the phone took it: the core does not ask whether it may ring
    let (r, entries) = turn("timer_set", json!({"seconds": 600}), false, &["ring_timer"]);
    assert_eq!(r["done"][0]["result"], json!({"ok": true, "seconds": 600, "ends_at": "2026-11-18T14:10"}));
    assert_eq!((r["replies"].as_array().unwrap().len(), entries.len()), (1, 1));
    let (r, _) = turn("timer_set", json!({"seconds": 600}), false, &["ring_exact"]);
    assert_eq!(r["done"][0]["result"], json!({"ok": true, "seconds": 600, "ends_at": "2026-11-18T14:10", "may_ring_late": true}));
}

#[test]
fn a_reminder_is_kept_and_the_model_learns_that_it_stays_silent() {
    let (r, entries) = turn("reminder_create", json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"}), true, &["ring_reminder"]);
    assert_eq!(r["done"][0]["result"], json!({"ok": true, "title": "Oma", "at": "2026-11-19T16:00", "will_ring": false, "permission": "own_notifications"}));
    assert_eq!((entries.len(), &entries[0]["pending"]), (1, &json!(true)), "the app can plan it again later");
}

#[test]
fn a_permission_is_missing_only_for_the_kind_it_belongs_to() {
    // reminders may ring, timers may not: the reminder was refused for another reason, and the other way round
    let oma = || json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"});
    let (r, _) = turn("timer_set", json!({"seconds": 600}), true, &["ring_timer"]);
    assert_eq!(r["done"][0]["result"], json!({"ok": false, "error": "denied", "permission": "own_notifications"}));
    let (r, _) = turn("reminder_create", oma(), true, &["ring_timer"]);
    assert_eq!(r["done"][0]["result"], json!({"ok": true, "title": "Oma", "at": "2026-11-19T16:00", "will_ring": false}));
    let (r, _) = turn("timer_set", json!({"seconds": 600}), true, &["ring_reminder"]);
    assert_eq!(r["done"][0]["result"], json!({"ok": false, "error": "failed"}));
    let (r, _) = turn("reminder_create", oma(), true, &["ring_reminder"]);
    assert_eq!(r["done"][0]["result"], json!({"ok": true, "title": "Oma", "at": "2026-11-19T16:00", "will_ring": false, "permission": "own_notifications"}));
}
