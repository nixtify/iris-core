//! A question that waits for the user's yes stays open over the turns of a conversation, and the app is told of it in
//! every result. Through `agent_turn`, with a fake phone and a fake model that agrees to whatever it can. Invented
//! examples.

mod common;

use common::*;
use iris_ffi::IrisCore;
use serde_json::{json, Value};
use std::sync::Arc;

/// Iris asks whether to send Alex an answer.
fn asked() -> (Arc<IrisCore>, Fake, Value) {
    let (core, fake) = setup(vec![(200, calls(&[("notification_reply", json!({"message": "Bin gleich da.", "from": "Alex"}))]))]);
    let q = say(&core, "Antworte Alex, dass ich gleich da bin", &[]);
    assert_eq!(q["kind"], "confirm", "{q}");
    (core, fake, q)
}

fn sent(fake: &Fake) -> usize {
    fake.0.lock().unwrap().replies.len()
}

/// The user says `words`, and the model takes them for a yes.
fn agree(core: &IrisCore, fake: &Fake, q: &Value, words: &str) -> Value {
    fake.replies(vec![agrees(&q["id"], "notification_reply"), text("Gesendet.")]);
    say(core, words, &[])
}

#[test]
fn the_app_gets_everything_the_question_needs() {
    let (core, _, q) = asked();
    let args = json!({"message": "Bin gleich da.", "from": "Alex", "app": "Messenger"});
    let open = json!({"id": q["id"], "action": "notification.reply", "args": args, "risk": "send", "asked": true, "opened_at": NOW, "yes_text": "Ja, an Alex senden"});
    assert_eq!(q["open"], json!([open]));
    assert_eq!(json!(common::open(&core)), q["open"]);
    for (field, value) in open.as_object().unwrap() {
        assert_eq!(&q[field], value, "{field}: {q}");
    }
}

#[test]
fn the_sentence_iris_offers_sends_once() {
    let (core, fake, q) = asked();
    let r = agree(&core, &fake, &q, q["yes_text"].as_str().unwrap());
    assert_eq!((&r["kind"], &r["open"], sent(&fake)), (&json!("answer"), &json!([]), 1), "{r}");
    assert_eq!((&r["done"][0]["id"], r["replies"].as_array().unwrap().len()), (&json!("notification.reply"), 1), "with the skill's reply: {r}");
    assert_eq!(decide(&core, q["id"].as_str().unwrap(), true)["error"], "not_found");
    assert_eq!(sent(&fake), 1);
}

#[test]
fn a_yes_that_does_not_name_it_brings_the_same_question() {
    let (core, fake, q) = asked();
    let r = agree(&core, &fake, &q, "Sieht gut aus");
    assert_eq!((&r["kind"], &r["id"], &r["needs_named"], sent(&fake)), (&json!("confirm"), &q["id"], &json!(true), 0), "{r}");
    // the answer goes on with the turn that asked last, here with a yes
    let r = agree(&core, &fake, &q, "Ja, an Alex senden");
    assert_eq!((&r["kind"], sent(&fake)), (&json!("answer"), 1), "{r}");
}

#[test]
fn whatever_came_between_a_plain_yes_is_no_answer_to_it() {
    let calendar = || calls(&[("calendar_event", json!({"title": "Yoga", "date": "2026-11-20", "time": "18:00"}))]);
    type Happens<'a> = &'a dyn Fn(&IrisCore, &Fake) -> Value;
    let between: [(&str, Happens); 5] = [
        ("an answer", &|core, fake| {
            fake.replies(vec![text("Sonnig.")]);
            say(core, "Wie wird das Wetter", &[])
        }),
        ("a failure", &|core, fake| {
            fake.replies(vec![]);
            say(core, "Wie wird das Wetter", &[])
        }),
        ("the phone, offline", &|core, _| {
            let r = json!({"text": "Stell einen Timer auf fünf Minuten", "lang": "de", "online": false, "settings": {"mode": "only_ai", "model": null, "thinking": "off"}});
            serde_json::from_str(&core.agent_turn(r.to_string())).unwrap()
        }),
        ("the phone, by its mode", &|core, _| {
            let r = json!({"text": "Stell einen Timer auf fünf Minuten", "lang": "de", "online": true, "settings": {"mode": "local", "model": null, "thinking": "off"}});
            serde_json::from_str(&core.agent_turn(r.to_string())).unwrap()
        }),
        ("a request that is none", &|core, _| serde_json::from_str(&core.agent_turn("{}".into())).unwrap()),
    ];
    for (what, happens) in between {
        let (core, fake) = setup_with(vec![(200, calendar())], true);
        let q = say(&core, "Trag Yoga am Freitag um 18 Uhr ein", &[]);
        assert_eq!((&q["kind"], &q["risk"], &q["asked"]), (&json!("confirm"), &json!("act"), &json!(true)), "{q}");
        let r = happens(&core, &fake);
        assert_eq!((&r["open"][0]["id"], &r["open"][0]["asked"]), (&q["id"], &json!(false)), "{what}: {r}");
        let yes = |words: &str| {
            fake.replies(vec![calls(&[("confirm_decide", json!({"id": q["id"], "decision": "yes"}))]), text("Eingetragen.")]);
            say(&core, words, &[])
        };
        let again = yes("Ja");
        assert_eq!((&again["kind"], &again["id"], &again["opened_at"]), (&json!("confirm"), &q["id"], &q["opened_at"]), "{what}: {again}");
        let r = yes("Ja");
        assert_eq!((&r["kind"], &r["done"][0]["id"]), (&json!("answer"), &json!("calendar.event")), "{what}: {r}");
    }
}

#[test]
fn the_router_knows_that_a_question_is_open() {
    let (core, fake, q) = asked();
    let reason = |words: &str| {
        fake.replies(vec![text("Läuft.")]);
        say(&core, words, &[])["reason"].clone()
    };
    assert_eq!((&q["reason"], reason("Stell einen Timer auf fünf Minuten")), (&json!("ai"), json!("open_confirmation")));
    let r: Value = serde_json::from_str(&core.agent_cancel(q["id"].as_str().unwrap().into())).unwrap();
    assert_eq!(r, json!({"kind": "cancelled", "open": []}));
    assert_eq!(reason("Stell einen Timer auf fünf Minuten"), "ai");
}

#[test]
fn an_agreement_to_delete_by_its_sense_is_no_no() {
    let (core, fake) = setup_with(vec![(200, calls(&[("reminder_delete", json!({"title": "Zahnarzt"}))]))], true);
    let mut entry = iris_core::Entry::new("r1".into(), iris_core::EntryKind::Reminder, "Zahnarzt", NOW, "Europe/Berlin");
    entry.due_at = Some(NOW + 3_600_000);
    fake.0.lock().unwrap().entries = vec![serde_json::to_value(entry).unwrap()];
    let q = say(&core, "Lösch die Erinnerung Zahnarzt", &[]);
    fake.replies(vec![calls(&[("confirm_decide", json!({"id": q["id"], "decision": "yes"}))])]);
    let r = say(&core, "Ja, die brauche ich nicht mehr", &[]);
    assert_eq!((&r["kind"], &r["needs_named"], &r["yes_text"]), (&json!("confirm"), &json!(true), &json!("Ja, löschen")), "{r}");
    assert_eq!(fake.0.lock().unwrap().entries.len(), 1);
    fake.replies(vec![agrees(&q["id"], "reminder_delete"), text("Gelöscht.")]);
    say(&core, "Ja, löschen", &[]);
    assert!(fake.0.lock().unwrap().entries.is_empty());
}

#[test]
fn an_unknown_id_does_nothing_and_hides_nothing() {
    let (core, fake, q) = asked();
    for r in [core.agent_confirm("x".into(), true, String::new()), core.agent_confirm("x".into(), false, String::new()), core.agent_cancel(String::new())] {
        let r: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(r, json!({"kind": "failed", "error": "not_found", "open": q["open"]}));
    }
    assert_eq!(sent(&fake), 0);
}

#[test]
fn after_ten_minutes_neither_words_nor_the_tick_send_anything() {
    const TEN: i64 = 10 * 60_000;
    let (core, fake, q) = asked();
    fake.0.lock().unwrap().later = TEN - 1;
    assert_eq!(open(&core).len(), 1);
    fake.0.lock().unwrap().later = TEN;
    assert!(open(&core).is_empty());
    let r = agree(&core, &fake, &q, "Ja, an Alex senden");
    assert_eq!((&r["kind"], &r["open"], sent(&fake)), (&json!("answer"), &json!([]), 0), "{r}");

    let (core, fake, q) = asked();
    fake.0.lock().unwrap().later = TEN;
    assert_eq!(decide(&core, q["id"].as_str().unwrap(), true), json!({"kind": "failed", "error": "expired", "open": []}));
    assert_eq!(sent(&fake), 0);
}
