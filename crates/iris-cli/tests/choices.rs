//! Whatever a language model is offered as a choice can be chosen: every entry of `choices` carries an `id`, and the same
//! call with that `id` reaches exactly this entry, whatever it is called. Nothing is guessed: an `id` that is gone finds
//! nothing. Against the real engine; names and texts are invented; now is Wednesday, 2026-11-18, 14:00 in Berlin.

use iris_cli::Session;
use iris_core::actions::registry;
use iris_core::{Entry, EntryKind, Notice};
use jiff::Zoned;
use serde_json::{json, Value};

const REPLY: &str = "notification.reply";

fn session() -> Session {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    Session::new(now.timestamp().as_millisecond(), "Europe/Berlin", "de")
}

/// Calls `action` as the tool loop does, checked and confirmed, and returns what the model gets.
fn call(s: &mut Session, action: &str, mut args: Value) -> Value {
    args["type"] = json!(action);
    let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
    let now = jiff::Timestamp::from_millisecond(s.host.0.lock().unwrap().now_ms).unwrap().in_tz("Europe/Berlin").unwrap();
    let checked = registry().check(&args, &all, &now).unwrap_or_else(|e| panic!("not valid: {args}: {e:?}"));
    let result = s.engine.execute(&checked.id, &checked.args, "de", true).tool_result();
    assert!(!s.engine.has_question(), "{action} asks although nobody can answer inside the loop");
    result
}

fn with(args: &Value, more: Value) -> Value {
    let mut args = args.clone();
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    args
}

/// The ids of the choices in `result`, which must have failed with `code`.
fn ids(result: &Value, code: &str, list: &str) -> Vec<String> {
    assert_eq!((&result["ok"], &result["error"]), (&json!(false), &json!(code)), "{result}");
    let ids: Vec<String> = result[list].as_array().unwrap_or_else(|| panic!("no {list}: {result}")).iter().map(|c| c["id"].as_str().unwrap().to_string()).collect();
    assert!(ids.iter().all(|id| id.chars().all(|c| c.is_ascii_alphanumeric())), "{ids:?}");
    ids
}

fn entries(s: &Session, kind: EntryKind) -> Vec<Entry> {
    let mut all = s.store.all(Some(kind));
    all.sort_by(|a, b| a.id.cmp(&b.id));
    all
}

fn notice(key: &str, app: &str, title: &str, text: &str) -> Notice {
    Notice { key: key.into(), app: app.into(), title: title.into(), text: text.into(), can_reply: true }
}

/// Offers the choices of `args`, which fit several entries, and picks each in a fresh world: `action` then changes one
/// entry, another one for each choice.
fn every_choice_is_reached(kind: EntryKind, fill: &dyn Fn(&mut Session), action: &str, args: Value) {
    let start = || {
        let mut s = session();
        fill(&mut s);
        s
    };
    let count = ids(&call(&mut start(), action, args.clone()), "ambiguous", "choices").len();
    assert!(count > 1);
    let mut reached = Vec::new();
    for pick in 0..count {
        let mut s = start();
        let before = entries(&s, kind);
        let offered = call(&mut s, action, args.clone());
        assert_eq!(entries(&s, kind), before, "{action} changed something although it was unclear");
        let id = &ids(&offered, "ambiguous", "choices")[pick];
        let done = call(&mut s, action, with(&args, json!({"id": id})));
        assert_eq!(done["ok"], true, "{action} {id}: {done}");
        let after = entries(&s, kind);
        let changed: Vec<&Entry> = before.iter().filter(|e| !after.contains(e)).collect();
        assert_eq!(changed.len(), 1, "{action} {id} touches one entry");
        reached.push(changed[0].id.clone());
    }
    reached.sort();
    reached.dedup();
    assert_eq!(reached.len(), count, "{action}: every choice is another entry");
}

fn timer(s: &mut Session, seconds: i64, label: Option<&str>) {
    let args = label.map_or(json!({"seconds": seconds}), |l| json!({"seconds": seconds, "label": l}));
    assert_eq!(call(s, "timer.set", args)["ok"], true);
}

fn reminder(s: &mut Session, title: &str, date: &str) {
    assert_eq!(call(s, "reminder.create", json!({"title": title, "date": date, "time": "09:00"}))["ok"], true);
}

#[test]
fn every_timer_on_offer_can_be_chosen() {
    let unnamed = |s: &mut Session| [600, 900].into_iter().for_each(|secs| timer(s, secs, None));
    let one_unnamed = |s: &mut Session| [(600, None), (900, Some("Nudeln"))].into_iter().for_each(|(secs, label)| timer(s, secs, label));
    let twins = |s: &mut Session| [600, 600].into_iter().for_each(|secs| timer(s, secs, Some("Eier")));
    let paused_twins = |s: &mut Session| {
        twins(s);
        for id in ids(&call(s, "timer.pause", json!({})), "ambiguous", "choices") {
            assert_eq!(call(s, "timer.pause", json!({"id": id}))["paused"], true);
        }
    };
    for (action, args) in [("timer.cancel", json!({})), ("timer.pause", json!({})), ("timer.extend", json!({"seconds": 60}))] {
        every_choice_is_reached(EntryKind::Timer, &unnamed, action, args.clone());
        every_choice_is_reached(EntryKind::Timer, &one_unnamed, action, args.clone());
        every_choice_is_reached(EntryKind::Timer, &twins, action, with(&args, json!({"label": "Eier"})));
    }
    every_choice_is_reached(EntryKind::Timer, &paused_twins, "timer.resume", json!({"label": "Eier"}));
}

#[test]
fn every_reminder_on_offer_can_be_chosen() {
    let twins = |s: &mut Session| [0, 1].into_iter().for_each(|_| reminder(s, "Zahnarzt", "2026-11-20"));
    let parts = |s: &mut Session| ["Zahnarzt", "Zahnarzt Rechnung"].into_iter().for_each(|title| reminder(s, title, "2026-11-20"));
    for (fill, title) in [(&twins as &dyn Fn(&mut Session), "Zahnarzt"), (&parts, "zahn")] {
        every_choice_is_reached(EntryKind::Reminder, fill, "reminder.delete", json!({"title": title}));
        every_choice_is_reached(EntryKind::Reminder, fill, "reminder.move", json!({"title": title, "date": "2026-11-21", "time": "10:00"}));
        every_choice_is_reached(EntryKind::Reminder, fill, "reminder.rename", json!({"title": title, "new_title": "Kontrolle"}));
    }
}

/// Answers each choice of `from` once and returns the keys of the notifications that got the answers, in that order.
fn answered(notices: &[Notice], from: Option<&str>) -> Vec<String> {
    let args = from.map_or(json!({"message": "Ja."}), |f| json!({"message": "Ja.", "from": f}));
    let mut s = session();
    s.host.0.lock().unwrap().notices = notices.to_vec();
    let offered = call(&mut s, REPLY, args.clone());
    assert!(s.host.0.lock().unwrap().replies.is_empty(), "nothing is sent while it is unclear to whom");
    for id in ids(&offered, "ambiguous", "choices") {
        assert_eq!(call(&mut s, REPLY, with(&args, json!({"id": id})))["ok"], true);
    }
    let replies = s.host.0.lock().unwrap().replies.clone();
    replies.into_iter().map(|(key, _)| key).collect()
}

#[test]
fn every_conversation_on_offer_can_be_answered() {
    let sam = notice("a", "Messenger", "Sam", "Kommst du?");
    let samira = notice("b", "Messenger", "Samira", "Bis morgen!");
    let app = notice("c", "Messenger", "", "Neue Nachricht");
    let other_sam = notice("d", "Messenger", "Sam", "Hast du das Buch?");
    let mail_sam = notice("e", "Mail", "Sam", "Kommst du?");
    assert_eq!(answered(&[sam.clone(), samira], None), ["a", "b"]);
    assert_eq!(answered(&[sam.clone(), app], None), ["a", "c"]);
    assert_eq!(answered(&[sam.clone(), other_sam, mail_sam], Some("Sam")), ["a", "d", "e"]);
    // the same in everything but the key
    let twin = Notice { key: "f".into(), ..sam.clone() };
    assert_eq!(answered(&[sam, twin], Some("Sam")), ["a", "f"]);
}

#[test]
fn a_name_that_fits_exactly_goes_before_one_that_contains_it() {
    let mut s = session();
    let reply = |s: &mut Session, from: &str| {
        s.host.0.lock().unwrap().replies.clear();
        let result = call(s, REPLY, json!({"message": "Ja.", "from": from}));
        let to: Vec<String> = s.host.0.lock().unwrap().replies.iter().map(|(key, _)| key.clone()).collect();
        (result, to)
    };
    s.host.0.lock().unwrap().notices = vec![notice("a", "Messenger", "Samira", "Bis morgen!"), notice("b", "Messenger", "Sam", "Kommst du?"), notice("c", "Messenger", "", "Neue Nachricht")];
    assert_eq!(reply(&mut s, "sam"), (json!({"ok": true, "to": "Sam", "confirmed": false}), vec!["b".to_string()]));
    // the app is no sender: all its conversations are meant
    let (unclear, to) = reply(&mut s, "Messenger");
    assert_eq!((ids(&unclear, "ambiguous", "choices").len(), to.len()), (3, 0));
    // Sam wrote, but cannot be answered: the answer does not go to Samira
    s.host.0.lock().unwrap().notices[1].can_reply = false;
    assert_eq!(reply(&mut s, "Sam"), (json!({"ok": false, "error": "not_found"}), vec![]));
}

#[test]
fn a_notification_without_a_sender_does_not_take_the_reply_unasked() {
    let mut s = session();
    s.host.0.lock().unwrap().notices = vec![notice("a", "Messenger", "Sam", "Kommst du?"), notice("b", "Mail", " ", "Neue Nachricht")];
    let offered = call(&mut s, REPLY, json!({"message": "Ja."}));
    assert_eq!(ids(&offered, "ambiguous", "choices").len(), 2);
    assert!(s.host.0.lock().unwrap().replies.is_empty());
    // a title of white space names nobody: the app stands in for it
    assert_eq!(offered["choices"][1]["from"], "Mail");
}

#[test]
fn the_name_of_an_app_does_not_hide_its_conversations() {
    // the app's own notification, without a title or named like the app, that cannot be answered
    for title in ["", " ", "Messenger", "messenger "] {
        let mut s = session();
        let own = Notice { can_reply: false, ..notice("c", "Messenger", title, "2 neue Nachrichten") };
        s.host.0.lock().unwrap().notices = vec![notice("a", "Messenger", "Alex", "Kommst du?"), notice("b", "Messenger", "Kim", "Bis morgen!"), own];
        let offered = call(&mut s, REPLY, json!({"message": "Ja.", "from": "Messenger"}));
        assert_eq!(ids(&offered, "ambiguous", "choices").len(), 2, "{title:?}");
        // the only conversation of the app is the one that is meant
        s.host.0.lock().unwrap().notices.remove(1);
        assert_eq!(call(&mut s, REPLY, json!({"message": "Ja.", "from": "Messenger"}))["to"], "Alex", "{title:?}");
    }
}

#[test]
fn the_beginning_of_a_key_is_no_id_and_a_long_name_is_cut() {
    let mut s = session();
    let name = "Klassengruppe ".repeat(10);
    s.host.0.lock().unwrap().notices = vec![notice("4915550000", "Messenger", &name, "Hallo"), notice("b", "Messenger", "Sam", "Hallo")];
    ids(&call(&mut s, REPLY, json!({"message": "Ja.", "id": "49155500"})), "not_found", "choices");
    let read = call(&mut s, "notification.read", json!({}));
    assert_eq!(read["notifications"][0]["from"].as_str().unwrap().chars().count(), 80);
}

#[test]
fn choices_that_look_alike_show_what_tells_them_apart() {
    let mut s = session();
    let long = "Hast du das Buch noch, das ich dir im Sommer für die Fahrt nach Musterstadt geliehen habe?";
    s.host.0.lock().unwrap().notices = vec![notice("a", "Messenger", "Sam", "Kommst du?"), notice("b", "Messenger", "Sam", long), notice("c", "Mail", "Sam", "Rechnung")];
    let mut offered = call(&mut s, REPLY, json!({"message": "Ja."}));
    assert_eq!(ids(&offered, "ambiguous", "choices").len(), 3);
    offered["choices"].as_array_mut().unwrap().iter_mut().for_each(|c| drop(c.as_object_mut().unwrap().remove("id")));
    let start: String = long.chars().take(60).collect();
    assert_eq!(offered["choices"], json!([{"from": "Sam", "app": "Messenger", "text": "Kommst du?"}, {"from": "Sam", "app": "Messenger", "text": start}, {"from": "Sam", "app": "Mail"}]));
    // the key of a notification can hold a phone number: it stays on the phone
    s.host.0.lock().unwrap().notices = (0..25).map(|i| notice(&format!("0|messenger|4915550000{i:02}|1"), "Messenger", &format!("Kontakt {i}"), "Hallo")).collect();
    let offered = call(&mut s, REPLY, json!({"message": "Ja."}));
    assert_eq!((ids(&offered, "ambiguous", "choices").len(), &offered["more"]), (20, &json!(5)));
    assert!(!offered.to_string().contains("491555"), "{offered}");
}

#[test]
fn an_id_decides_alone_and_an_old_one_finds_nothing() {
    let mut s = session();
    [("Zahnarzt", "2026-11-20"), ("Zahnarzt", "2026-11-23")].into_iter().for_each(|(title, date)| reminder(&mut s, title, date));
    let old = ids(&call(&mut s, "reminder.delete", json!({"title": "Zahnarzt"})), "ambiguous", "choices");
    // the name beside the id is not looked at
    assert_eq!(call(&mut s, "reminder.delete", json!({"title": "Oma", "id": old[0]}))["at"], "2026-11-20T09:00");
    // now one is left that the title fits, but the id names the other: nothing happens
    let gone = call(&mut s, "reminder.delete", json!({"title": "Zahnarzt", "id": old[0]}));
    assert_eq!(ids(&gone, "not_found", "reminders"), [old[1].as_str()], "{gone}");
    assert_eq!(entries(&s, EntryKind::Reminder).len(), 1);

    [Some("Eier"), Some("Nudeln")].into_iter().for_each(|label| timer(&mut s, 600, label));
    let old = ids(&call(&mut s, "timer.cancel", json!({})), "ambiguous", "choices");
    assert_eq!(call(&mut s, "timer.cancel", json!({"id": old[0], "all": true}))["cancelled"].as_array().unwrap().len(), 1, "one id is one timer");
    // a new timer does not take over an old id
    timer(&mut s, 600, Some("Eier"));
    for action in ["timer.cancel", "timer.pause", "timer.resume"] {
        assert_eq!(ids(&call(&mut s, action, json!({"label": "Eier", "id": old[0]})), "not_found", "timers").len(), 2);
    }

    s.host.0.lock().unwrap().notices = vec![notice("a", "Messenger", "Sam", "Kommst du?"), notice("b", "Messenger", "Samira", "Bis morgen!")];
    let old = ids(&call(&mut s, REPLY, json!({"message": "Ja."})), "ambiguous", "choices");
    s.host.0.lock().unwrap().notices.remove(0);
    assert_eq!(ids(&call(&mut s, REPLY, json!({"message": "Ja.", "from": "Sam", "id": old[0]})), "not_found", "choices"), [old[1].as_str()]);
    assert!(s.host.0.lock().unwrap().replies.is_empty());
}

#[test]
fn an_id_needs_no_name_beside_it() {
    let mut s = session();
    // a title that is no plain phrase: the model cannot repeat it as an argument
    for _ in 0..2 {
        s.say("Erinnere mich am Freitag um neun an Version 2.0 testen");
    }
    let titles: Vec<String> = entries(&s, EntryKind::Reminder).into_iter().map(|e| e.title).collect();
    assert_eq!(titles, ["Version 2.0 testen"; 2]);
    let offered = ids(&call(&mut s, "reminder.delete", json!({"title": "Version"})), "ambiguous", "choices");
    let moved = call(&mut s, "reminder.move", json!({"id": offered[0], "date": "2026-11-21", "time": "10:00"}));
    assert_eq!((&moved["title"], &moved["at"]), (&json!("Version 2.0 testen"), &json!("2026-11-21T10:00")), "{moved}");
    assert_eq!(call(&mut s, "reminder.rename", json!({"title": "Version 2.0 testen", "id": offered[0], "new_title": "Kontrolle"}))["title"], "Kontrolle");
    assert_eq!(call(&mut s, "reminder.delete", json!({"title": "Version 2.0 testen", "id": offered[1]}))["ok"], true);
    assert_eq!(entries(&s, EntryKind::Reminder).into_iter().map(|e| e.title).collect::<Vec<_>>(), ["Kontrolle"]);

    timer(&mut s, 600, Some("Eier"));
    let id = &ids(&call(&mut s, "timer.pause", json!({"label": "Reis"})), "not_found", "timers")[0];
    assert_eq!(call(&mut s, "timer.pause", json!({"label": "Eier (4 Min.)", "id": id}))["paused"], true);

    s.host.0.lock().unwrap().notices = vec![notice("a", "Messenger", "Dr. Muster", "Bis morgen!"), notice("b", "Messenger", "Sam", "Kommst du?")];
    let id = &ids(&call(&mut s, REPLY, json!({"message": "Ja."})), "ambiguous", "choices")[0];
    assert_eq!(call(&mut s, REPLY, json!({"message": "Ja.", "from": "Dr. Muster", "id": id}))["to"], "Dr. Muster");
}

#[test]
fn an_offered_id_is_the_only_one_among_all_conversations() {
    let mut s = session();
    // the codes of n1445 and n1892 begin with the same four characters
    s.host.0.lock().unwrap().notices = vec![notice("n1445", "Messenger", "Sam", "Kommst du?"), notice("b", "Mail", "Sam", "Rechnung"), notice("n1892", "Messenger", "Kim", "Hallo")];
    let offered = ids(&call(&mut s, REPLY, json!({"message": "Ja.", "from": "Sam"})), "ambiguous", "choices");
    assert_eq!(offered.iter().map(String::len).collect::<Vec<_>>(), [5, 4], "{offered:?}");
    assert_eq!(call(&mut s, REPLY, json!({"message": "Ja.", "id": offered[0]}))["to"], "Sam");
    assert_eq!(s.host.0.lock().unwrap().replies, [("n1445".to_string(), "Ja.".to_string())]);
}

#[test]
fn several_timers_go_only_when_all_are_meant() {
    let mut s = session();
    for label in ["Eier", "Eier", "Nudeln"] {
        timer(&mut s, 600, Some(label));
    }
    assert_eq!(ids(&call(&mut s, "timer.cancel", json!({"label": "Eier"})), "ambiguous", "choices").len(), 2);
    assert_eq!(entries(&s, EntryKind::Timer).len(), 3, "nothing is cancelled");
    // "both egg timers": the pasta goes on
    assert_eq!(call(&mut s, "timer.cancel", json!({"label": "Eier", "all": true}))["cancelled"].as_array().unwrap().len(), 2);
    assert_eq!(entries(&s, EntryKind::Timer).iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Nudeln"]);
}

#[test]
fn a_reminder_that_is_not_there_is_answered_with_those_that_are() {
    let mut s = session();
    assert_eq!(call(&mut s, "reminder.delete", json!({"title": "Oma"})), json!({"ok": false, "error": "not_found", "reminders": []}));
    for day in 1..=12 {
        reminder(&mut s, &format!("Termin {day}"), &format!("2026-12-{day:02}"));
    }
    let missed = call(&mut s, "reminder.move", json!({"title": "Oma", "date": "2026-11-20", "time": "10:00"}));
    let offered = ids(&missed, "not_found", "reminders");
    assert_eq!((offered.len(), &missed["more"], &missed["reminders"][0]["title"]), (10, &json!(2), &json!("Termin 1")));
    assert_eq!(call(&mut s, "reminder.delete", json!({"title": "Oma", "id": offered[3]}))["title"], "Termin 4");
}
