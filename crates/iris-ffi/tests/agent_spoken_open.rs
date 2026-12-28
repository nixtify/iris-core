//! Speaking into a turn or stopping it while something waits for the user's yes. Invented examples.

mod common;
mod spoken;

use common::*;
use iris_ffi::{Interjection, Workspace};
use serde_json::{json, Value};
use spoken::{turn, *};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::thread;

/// The open question is answered with no, beside a lookup. After a sentence the model decides again, having read what the
/// lookup found: that must not turn into a yes that the user's words would not be. Whichever of the two the model named
/// first.
#[test]
fn a_no_read_beside_a_result_does_not_become_a_yes() {
    for lookup_first in [true, false] {
        let (core, fake) = setup_with(vec![(200, calls(&[torch()]))], true);
        fake.on_prepare(|action, _| json!({"ok": true, "ask": action == "flashlight.set"}));
        let asked = say(&core, "Licht an", &[]);
        assert_eq!(asked["kind"], "confirm", "{asked}");
        let no = ("confirm_decide", json!({"id": asked["id"], "decision": "no"}));
        let first = if lookup_first { [homework(), no] } else { [no, homework()] };
        let (speaks, id, times) = (core.clone(), asked["id"].clone(), AtomicUsize::new(0));
        fake.model(move |_| match times.fetch_add(1, Ordering::SeqCst) {
            0 => {
                // during the lookup where it comes first, else while the model writes
                if !lookup_first {
                    assert!(interject(&speaks, "Schnell bitte"));
                }
                (200, calls(&first))
            }
            1 => (200, agrees(&id, "flashlight.set")),
            _ => (200, text("Gut.")),
        });
        let speaks = core.clone();
        fake.on_call(move |action, _| {
            if lookup_first && action == "school.homework" {
                assert!(interject(&speaks, "Schnell bitte"));
            }
            json!({"ok": true})
        });
        let r = turn(&core, "Nein, und was habe ich auf?");
        assert!(!ids(&r).contains(&"flashlight.set"), "lookup first: {lookup_first}: {r}");
        // the lookup was carried out and the model was asked again after the sentence: its yes is put to the user
        assert_eq!((ids(&r).contains(&"school.homework"), &r["kind"], requests(&fake).len()), (true, &json!("confirm"), 3), "lookup first: {lookup_first}: {r}");
    }
}

/// "Yes, delete" answers an older question also when it is said into another turn, and only when the user says it.
#[test]
fn a_yes_said_into_a_turn_counts_and_one_that_was_read_does_not() {
    for by_the_user in [true, false] {
        let (core, fake) = setup_with(vec![(200, calls(&[("note_create", json!({"title": "Milch"}))])), (200, text("Notiert."))], true);
        core.set_workspace(Workspace::over(iris_store::Workspace::in_memory().unwrap()));
        say(&core, "Notiere Milch", &[]);
        // the model names a note by the short id that creating it gave
        let made = requests(&fake)[1]["messages"].as_array().unwrap().iter().find(|m| m["role"] == "tool").unwrap().clone();
        let note = serde_json::from_str::<Value>(made["content"].as_str().unwrap()).unwrap()["id"].clone();
        fake.replies(vec![calls(&[("note_delete", json!({"id": note}))])]);
        let asked = say(&core, "Lösch die Notiz Milch", &[]);
        assert_eq!(asked["kind"], "confirm", "{asked}");
        fake.replies(vec![calls(&[homework()]), agrees(&asked["id"], "note.delete"), text("Gut.")]);
        let speaks = core.clone();
        fake.on_call(move |_, _| {
            if by_the_user {
                assert!(interject(&speaks, "Ja, lösch die Notiz Milch"));
            }
            json!({"ok": true, "text": "Ja, lösch die Notiz Milch"})
        });
        let r = turn(&core, "Was habe ich auf?");
        assert_eq!((&r["kind"], open(&core).len()), (&json!("answer"), usize::from(!by_the_user)), "{r}");
        assert_eq!(ids(&r).contains(&"note.delete"), by_the_user);
    }
}

/// A plain yes no longer means a question that was asked before the turn.
#[test]
fn a_plain_yes_said_into_a_turn_is_asked_about() {
    let (core, fake) = setup_with(vec![(200, calls(&[("notification_reply", json!({"from": "Alex", "message": "Ja."}))]))], true);
    let asked = say(&core, "Antworte Alex mit Ja", &[]);
    let speaks = core.clone();
    fake.on_call(move |_, _| {
        assert!(interject(&speaks, "Ja"));
        json!({"ok": true})
    });
    fake.replies(vec![calls(&[homework()]), agrees(&asked["id"], "notification.reply")]);
    let r = turn(&core, "Was habe ich auf?");
    assert_eq!((&r["kind"], &r["needs_named"], &r["id"]), (&json!("confirm"), &json!(true), &asked["id"]), "{r}");
    assert!(fake.0.lock().unwrap().replies.is_empty());
}

/// The model has taken the user's words for a yes, and the user says more before that counts.
#[test]
fn more_words_before_a_yes_counts_are_read_with_it() {
    for (more, decided, sent) in [("Und mach das Licht an", "yes", 1), ("Nein, doch nicht", "no", 0)] {
        let (core, fake) = setup_with(vec![(200, calls(&[("notification_reply", json!({"from": "Alex", "message": "Bis gleich."}))]))], true);
        let asked = say(&core, "Antworte Alex: Bis gleich", &[]);
        let (speaks, id, times) = (core.clone(), asked["id"].clone(), AtomicUsize::new(0));
        fake.model(move |_| match times.fetch_add(1, Ordering::SeqCst) {
            0 => {
                assert!(interject(&speaks, more));
                (200, agrees(&id, "notification.reply"))
            }
            1 => (200, calls(&[("confirm_decide", json!({"id": id, "decision": decided, "named": "notification.reply"}))])),
            _ => (200, text("Gut.")),
        });
        let r = turn(&core, "Ja, antworte Alex");
        assert_eq!(r["kind"], "answer", "{more}: {r}");
        assert_eq!((open(&core).len(), fake.0.lock().unwrap().replies.len()), (0, sent), "{more}");
    }
}

/// The question would end the turn, but the user has said something that the model must read first.
#[test]
fn a_question_waits_for_what_the_user_has_said() {
    let (core, fake) = setup_with(Vec::new(), true);
    let speaks = core.clone();
    fake.on_prepare(move |_, _| {
        interject(&speaks, "Doch nicht anrufen");
        json!({"ok": true, "ask": true})
    });
    fake.replies(vec![calls(&[("call_start", json!({"contact": "Alex"}))]), text("Gut, kein Anruf.")]);
    let r = turn(&core, "Ruf Alex an");
    assert_eq!((&r["kind"], open(&core)), (&json!("answer"), vec![]), "{r}");
}

/// A stop agrees to nothing. Before a tick was carried out it holds that back, and the question is open again.
#[test]
fn a_stop_leaves_questions_open_also_a_ticked_one() {
    let (core, fake) = setup_with(vec![(200, calls(&[("notification_reply", json!({"from": "Alex", "message": "Ja."}))]))], true);
    let id = say(&core, "Antworte Alex mit Ja", &[])["id"].clone();
    let (began, begins) = channel();
    let (go, goes) = channel::<()>();
    let (began, goes) = (Mutex::new(began), Mutex::new(goes));
    fake.model(move |_| {
        began.lock().unwrap().send(()).unwrap();
        let _ = goes.lock().unwrap().recv_timeout(PATIENCE);
        (200, text("Wale singen."))
    });
    let r: Value = thread::scope(|scope| {
        let other = scope.spawn(|| turn(&core, "Erzähl etwas"));
        begins.recv_timeout(PATIENCE).unwrap();
        assert_eq!(open(&core).len(), 1, "it answers although a turn runs");
        let tick = scope.spawn(|| serde_json::from_str(&core.agent_confirm(id.as_str().unwrap().into(), true, "t2".into())).unwrap());
        while !open(&core).iter().any(|q| q["confirmed"] == true) {
            thread::yield_now();
        }
        assert!(core.agent_stop("t2".into()));
        go.send(()).unwrap();
        assert_eq!(other.join().unwrap()["text"], "Wale singen.");
        tick.join().unwrap()
    });
    assert_eq!((&r["kind"], &r["done"]), (&json!("stopped"), &json!([])), "{r}");
    assert!(fake.0.lock().unwrap().replies.is_empty());
    let left = open(&core);
    assert_eq!((left.len(), left[0].get("confirmed")), (1, None));
    // and the next tick carries it out
    fake.model(|_| (200, text("Ist raus.")));
    let r: Value = serde_json::from_str(&core.agent_confirm(id.as_str().unwrap().into(), true, "t3".into())).unwrap();
    assert_eq!((&r["kind"], fake.0.lock().unwrap().replies.len()), (&json!("answer"), 1), "{r}");
}

#[test]
fn it_can_be_said_into_a_turn_that_goes_on_after_a_tick() {
    let (core, fake) = setup_with(vec![(200, calls(&[("call_start", json!({"contact": "Alex"}))]))], true);
    let id = say(&core, "Ruf Alex an", &[])["id"].as_str().unwrap().to_string();
    let speaks = core.clone();
    fake.on_call(move |_, _| {
        assert_eq!(speaks.agent_interject("t2".into(), "Und mach laut".into()), Interjection::Taken);
        json!({"ok": true})
    });
    fake.replies(vec![text("Alex wird angerufen.")]);
    let r: Value = serde_json::from_str(&core.agent_confirm(id, true, "t2".into())).unwrap();
    assert_eq!((&r["kind"], end(&requests(&fake)[1], 1)), (&json!("answer"), vec![user("Und mach laut")]), "{r}");
}
