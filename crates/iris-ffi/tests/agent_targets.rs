//! What the user confirms is what happens: the question names the real recipient or entry and not the model's word for
//! it, and whatever changes between the question and the yes, nobody else is written to and nothing else is deleted.
//! Through the whole tool loop (`agent_turn`, `agent_confirm`), with a fake phone and a fake model. Invented examples.

mod common;

use common::*;
use iris_core::{Entry, EntryKind};
use iris_ffi::IrisCore;
use serde_json::{json, Value};
use std::sync::Arc;

fn turn(core: &IrisCore, text: &str) -> Value {
    let model = json!({"provider": {"kind": "open_router"}, "model": "m", "private": false});
    let request = json!({
        "text": text,
        "lang": "de",
        "online": true,
        "settings": {"mode": "only_ai", "tier": "auto", "models": {"blitz": model, "standard": model, "max": model}},
        "options": {"deny_data_collection": true},
    });
    serde_json::from_str(&core.agent_turn(request.to_string())).unwrap()
}

fn yes(core: &IrisCore) -> Value {
    serde_json::from_str(&core.agent_confirm(true)).unwrap()
}

/// The model makes the call `name` and then answers; the phone shows `notices`.
fn asked(name: &str, args: Value, notices: Vec<Value>) -> (Arc<IrisCore>, Fake) {
    let (core, fake) = setup_with(vec![(200, calls(&[(name, args)])), (200, text("Erledigt."))], true);
    fake.0.lock().unwrap().notices = notices;
    (core, fake)
}

fn sent_to(fake: &Fake) -> Vec<String> {
    fake.0.lock().unwrap().replies.iter().map(|(key, _)| key.clone()).collect()
}

/// The result of the last tool call as the model read it.
fn told(fake: &Fake) -> Value {
    let w = fake.0.lock().unwrap();
    let last = w.requests.last().unwrap()["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["role"], "tool", "{last}");
    serde_json::from_str(last["content"].as_str().unwrap()).unwrap()
}

#[test]
fn the_question_names_the_one_who_gets_the_answer() {
    // Sam did not write, Samira did, and "Sam" is a part of "Samira"
    let (core, fake) = asked("notification_reply", json!({"message": "Bin gleich da.", "from": "Sam"}), vec![notice("k1", "Messenger", "Samira")]);
    let r = turn(&core, "Antworte Sam, dass ich gleich da bin");
    assert_eq!((&r["kind"], &r["args"]["from"]), (&json!("confirm"), &json!("Samira")), "{r}");
    assert!(sent_to(&fake).is_empty());
    yes(&core);
    assert_eq!(sent_to(&fake), ["k1"]);
}

#[test]
fn without_a_name_the_question_says_who_it_is() {
    let (core, fake) = asked("notification_reply", json!({"message": "Bin gleich da."}), vec![notice("k1", "Messenger", "Samira")]);
    let r = turn(&core, "Antworte, dass ich gleich da bin");
    assert_eq!(r["args"], json!({"message": "Bin gleich da.", "from": "Samira", "app": "Messenger"}), "{r}");
    yes(&core);
    assert_eq!(sent_to(&fake), ["k1"]);
    assert_eq!(told(&fake), json!({"ok": true, "to": "Samira", "confirmed": false}));
}

#[test]
fn a_sender_without_a_name_is_asked_about_by_the_app() {
    let (core, fake) = asked("notification_reply", json!({"message": "Ja."}), vec![notice("k1", "Mail", " ")]);
    assert_eq!(turn(&core, "Antworte mit Ja")["args"]["from"], "Mail");
    yes(&core);
    assert_eq!(sent_to(&fake), ["k1"]);
}

#[test]
fn when_nobody_or_several_fit_the_user_is_not_asked() {
    let nobody = asked("notification_reply", json!({"message": "Ja.", "from": "Max"}), vec![notice("k1", "Messenger", "Samira")]);
    let several = asked("notification_reply", json!({"message": "Ja."}), vec![notice("k1", "Messenger", "Sam"), notice("k2", "Messenger", "Samira")]);
    for ((core, fake), error) in [(nobody, "not_found"), (several, "ambiguous")] {
        let r = turn(&core, "Antworte mit Ja");
        assert_eq!((&r["kind"], r["done"].as_array().unwrap().len()), (&json!("answer"), 0), "{r}");
        assert!(!core.agent_waiting());
        assert_eq!(told(&fake)["error"], error);
        assert!(sent_to(&fake).is_empty());
    }
}

#[test]
fn a_chosen_id_leads_to_a_question_with_the_name_and_without_the_id() {
    let notices = vec![notice("0|messenger|49155500001|1", "Messenger", "Sam"), notice("0|mail|49155500002|1", "Mail", "Sam")];
    let (core, fake) = asked("notification_reply", json!({"message": "Ja.", "from": "Sam"}), notices);
    turn(&core, "Antworte Sam mit Ja");
    let id = told(&fake)["choices"][1]["id"].clone();
    fake.0.lock().unwrap().answers = vec![(200, calls(&[("notification_reply", json!({"message": "Ja.", "from": "Samira", "id": id}))])), (200, text("Gesendet."))].into();
    let r = turn(&core, "Dem aus der Mail");
    assert_eq!(r["args"], json!({"message": "Ja.", "from": "Sam", "app": "Mail"}), "the app tells two of one name apart: {r}");
    let r = yes(&core);
    assert_eq!(sent_to(&fake), ["0|mail|49155500002|1"]);
    // the key can hold a phone number: neither the app's question nor the model gets it
    assert!(!r.to_string().contains("491555"), "{r}");
    assert!(!json!(fake.0.lock().unwrap().requests).to_string().contains("491555"));
}

#[test]
fn whatever_comes_or_goes_before_the_yes_the_answer_goes_to_nobody_else() {
    // what the phone shows when the yes comes, and who gets the answer
    let samira = || notice("k1", "Messenger", "Samira");
    let closed = json!({"key": "k1", "app": "Messenger", "title": "Samira", "text": "Wo bist du?", "can_reply": false});
    for (then, sent) in [
        (vec![notice("k2", "Messenger", "Sam"), samira()], vec!["k1"]),
        (vec![], vec![]),
        (vec![notice("k2", "Messenger", "Sam")], vec![]),
        // Samira wrote again: another notification
        (vec![notice("k3", "Messenger", "Samira")], vec![]),
        // the same place now shows somebody else
        (vec![notice("k1", "Messenger", "Sam")], vec![]),
        (vec![closed], vec![]),
    ] {
        let (core, fake) = asked("notification_reply", json!({"message": "Bin gleich da.", "from": "Sam"}), vec![samira()]);
        assert_eq!(turn(&core, "Antworte Sam, dass ich gleich da bin")["args"]["from"], "Samira");
        fake.0.lock().unwrap().notices = then.clone();
        yes(&core);
        assert_eq!(sent_to(&fake), sent, "{then:?}");
        if sent.is_empty() {
            assert_eq!(told(&fake)["error"], "not_found", "{then:?}");
        }
    }
}

fn reminder(id: &str, title: &str) -> Value {
    let mut entry = Entry::new(id.into(), EntryKind::Reminder, title, NOW, "Europe/Berlin");
    // Friday, 2026-11-20, 09:00
    entry.due_at = Some(NOW + 43 * 3_600_000);
    serde_json::to_value(entry).unwrap()
}

fn titles(fake: &Fake) -> Vec<String> {
    fake.0.lock().unwrap().entries.iter().map(|e| e["title"].as_str().unwrap().to_string()).collect()
}

#[test]
fn deleting_a_reminder_asks_for_the_real_one_and_deletes_only_that() {
    // what the phone keeps when the yes comes, and what is left after it
    for (then, left) in [
        (vec![reminder("r1", "Zahnarzt")], vec![]),
        // one that fits the model's word better came in the meantime
        (vec![reminder("r1", "Zahnarzt"), reminder("r2", "Zahn")], vec!["Zahn"]),
        (vec![reminder("r2", "Zahn")], vec!["Zahn"]),
        // it has another name now: that is not what the user said yes to
        (vec![reminder("r1", "Oma anrufen")], vec!["Oma anrufen"]),
    ] {
        let (core, fake) = asked("reminder_delete", json!({"title": "zahn"}), vec![]);
        fake.0.lock().unwrap().entries = vec![reminder("r1", "Zahnarzt")];
        let r = turn(&core, "Lösch die Erinnerung Zahn");
        assert_eq!((&r["kind"], &r["args"]), (&json!("confirm"), &json!({"title": "Zahnarzt", "at": "2026-11-20T09:00"})), "{r}");
        assert_eq!(titles(&fake), ["Zahnarzt"], "nothing is deleted before the yes");
        fake.0.lock().unwrap().entries = then.clone();
        yes(&core);
        assert_eq!(titles(&fake), left, "{then:?}");
        assert_eq!(told(&fake)["ok"], json!(then[0]["title"] == "Zahnarzt"), "{then:?}");
    }
    let (core, fake) = asked("reminder_delete", json!({"title": "Zahnarzt"}), vec![]);
    fake.0.lock().unwrap().entries = vec![reminder("r1", "Zahnarzt"), reminder("r2", "Zahnarzt")];
    assert_eq!(turn(&core, "Lösch die Erinnerung Zahnarzt")["kind"], "answer");
    assert_eq!((&told(&fake)["error"], titles(&fake).len()), (&json!("ambiguous"), 2));
    // picked by its id alone: the question still has the title
    let id = told(&fake)["choices"][1]["id"].clone();
    fake.0.lock().unwrap().answers = vec![(200, calls(&[("reminder_delete", json!({"id": id}))])), (200, text("Gelöscht."))].into();
    assert_eq!(turn(&core, "Die zweite")["args"], json!({"title": "Zahnarzt", "at": "2026-11-20T09:00"}));
    yes(&core);
    assert_eq!(fake.0.lock().unwrap().entries.iter().map(|e| e["id"].clone()).collect::<Vec<_>>(), ["r1"]);
}

#[test]
fn a_title_with_punctuation_is_asked_about_and_deleted_as_it_is_kept() {
    // the model leaves out the full stop at the end
    for named in ["Mathe: S. 12 Nr. 3.", "Mathe: S. 12 Nr. 3"] {
        let (core, fake) = asked("reminder_delete", json!({"title": named}), vec![]);
        fake.0.lock().unwrap().entries = vec![reminder("r1", "Mathe"), reminder("r2", "Mathe: S. 12 Nr. 3.")];
        let r = turn(&core, "Lösch die Erinnerung Mathe Seite 12 Nummer 3");
        assert_eq!((&r["kind"], &r["args"]["title"]), (&json!("confirm"), &json!("Mathe: S. 12 Nr. 3.")), "{r}");
        yes(&core);
        assert_eq!(titles(&fake), ["Mathe"], "{named}");
        assert_eq!(told(&fake)["title"], "Mathe: S. 12 Nr. 3.");
    }
}

#[test]
fn deleting_all_reminders_says_how_many_and_spares_a_later_one() {
    let (core, fake) = asked("reminder_clear", json!({}), vec![]);
    fake.0.lock().unwrap().entries = vec![reminder("r1", "Zahnarzt"), reminder("r2", "Oma anrufen")];
    let r = turn(&core, "Lösch alle Erinnerungen");
    assert_eq!((&r["kind"], &r["args"]), (&json!("confirm"), &json!({"count": 2})), "{r}");
    fake.0.lock().unwrap().entries.push(reminder("r3", "Sport"));
    yes(&core);
    assert_eq!(titles(&fake), ["Sport"]);
    assert_eq!(told(&fake), json!({"ok": true, "deleted": 2}));
    // none there: nothing to ask about
    let (core, fake) = asked("reminder_clear", json!({}), vec![]);
    assert_eq!(turn(&core, "Lösch alle Erinnerungen")["kind"], "answer");
    assert_eq!(told(&fake), json!({"ok": true, "deleted": 0}));
}

#[test]
fn dismissing_the_next_alarm_says_when_it_rings() {
    // Thursday, 2026-11-19, 07:00
    let seven = NOW + 17 * 3_600_000;
    let ask = |args: Value, next: Option<i64>| {
        let (core, fake) = asked("alarm_dismiss", args, vec![]);
        fake.0.lock().unwrap().next_alarm = next;
        let r = turn(&core, "Schalte den Wecker aus");
        assert_eq!(r["kind"], "confirm", "{r}");
        (core, fake, r["args"].clone())
    };
    let (core, fake, args) = ask(json!({}), Some(seven));
    assert_eq!(args, json!({"at": "2026-11-19T07:00"}));
    yes(&core);
    assert_eq!(told(&fake)["ok"], true);
    // another alarm is the next one by now
    let (core, fake, _) = ask(json!({}), Some(seven));
    fake.0.lock().unwrap().next_alarm = Some(seven - 3_600_000);
    yes(&core);
    assert_eq!(told(&fake), json!({"ok": false, "error": "not_found", "at": "2026-11-19T07:00", "at_day": "thu tomorrow", "dismissed": false, "next": "2026-11-19T06:00", "next_day": "thu tomorrow"}));
    // the phone names none, or the user named one: the question has what there is
    assert_eq!(ask(json!({}), None).2, json!({}));
    assert_eq!(ask(json!({"time": "07:30"}), Some(seven)).2, json!({"time": "07:30"}));
}

#[test]
fn an_alarm_whose_time_has_come_by_the_yes_is_left_alone_and_the_model_learns_why() {
    const MINUTE: i64 = 60_000;
    // a daily alarm: Thursday, 2026-11-19, 06:45, and the day after; the user is asked a minute before
    let alarm = NOW + (16 * 60 + 45) * MINUTE;
    let friday = Some(alarm + 24 * 60 * MINUTE);
    let result = |parts: [Value; 3]| parts.iter().fold(json!({"ok": false, "error": "not_found", "dismissed": false}), |all, part| with(&all, part));
    let ringing = json!({"may_be_ringing": true});
    let on_friday = json!({"next": "2026-11-20T06:45", "next_day": "fri tomorrow"});
    let done = |more: Value| with(&json!({"ok": true, "confirmed": false}), &more);
    for (args, question, named, request) in [
        (json!({}), json!({"at": "2026-11-19T06:45"}), json!({"at": "2026-11-19T06:45", "at_day": "thu today"}), json!({"action": "dismiss_alarm"})),
        // whether the alarm of that time rings today, nobody knows: the question has no day
        (json!({"time": "06:45"}), json!({"time": "06:45"}), json!({"time": "06:45"}), json!({"action": "dismiss_alarm", "hour": 6, "minute": 45})),
    ] {
        let by_time = args != json!({});
        // the time from the alarm to the yes, the alarm the phone then names as its next, and what the model reads
        let mut cases = vec![
            (-MINUTE, Some(alarm), done(if by_time { named.clone() } else { json!({}) })),
            // it rings, or the user has turned it off by hand: nobody can tell, and the clock app would find the alarm of
            // the next day. The phone's next alarm is that one, or there is none
            (0, friday, result([named.clone(), ringing.clone(), on_friday.clone()])),
            (5 * MINUTE, None, result([named.clone(), ringing.clone(), json!({})])),
            // snoozed
            (3 * MINUTE, Some(alarm + 10 * MINUTE), result([named.clone(), ringing.clone(), json!({"next": "2026-11-19T06:55", "next_day": "thu today"})])),
        ];
        if !by_time {
            // still ahead, but not the next one any more
            cases.push((-1, friday, result([named.clone(), json!({}), on_friday.clone()])));
            cases.push((-MINUTE, None, result([named.clone(), json!({}), json!({})])));
        }
        for (after, then, expected) in cases {
            let (core, fake) = asked("alarm_dismiss", args.clone(), vec![]);
            let phone = |next: Option<i64>, now: i64| {
                let mut w = fake.0.lock().unwrap();
                (w.next_alarm, w.later) = (next, now - NOW);
            };
            phone(Some(alarm), alarm - MINUTE);
            assert_eq!(turn(&core, "Schalte den Wecker aus")["args"], question);
            phone(then, alarm + after);
            yes(&core);
            let case = format!("{args}, {after} ms after, next {then:?}");
            assert_eq!(told(&fake), expected, "{case}");
            assert_eq!(fake.0.lock().unwrap().device, if after < 0 && expected["ok"] == true { vec![request.clone()] } else { vec![] }, "{case}");
        }
    }
}

#[test]
fn an_alarm_that_comes_after_the_question_is_not_the_one_in_it() {
    // a daily alarm rings, so the phone names no next one; then the user turns it off by hand, and the next one is tomorrow's
    let (core, fake) = asked("alarm_dismiss", json!({}), vec![]);
    assert_eq!(turn(&core, "Schalte den Wecker aus")["args"], json!({}));
    fake.0.lock().unwrap().next_alarm = Some(NOW + 24 * 3_600_000);
    yes(&core);
    assert_eq!(told(&fake), json!({"ok": false, "error": "not_found", "dismissed": false, "next": "2026-11-19T14:00", "next_day": "thu tomorrow"}));
    assert!(fake.0.lock().unwrap().device.is_empty());
}

fn with(result: &Value, more: &Value) -> Value {
    let mut result = result.clone();
    result.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    result
}
