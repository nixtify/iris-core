//! The user speaks while Iris works (`agent_interject`) or stops her (`agent_stop`). Invented examples.

mod common;

use common::*;
use iris_ffi::{Interjection, IrisCore};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const TURN: &str = "t1";
const PATIENCE: Duration = Duration::from_secs(10);

/// One request that the app calls [`TURN`].
fn turn(core: &IrisCore, words: &str) -> Value {
    say_with(core, words, &[], json!({"turn": TURN}))
}

fn interject(core: &IrisCore, words: &str) -> bool {
    core.agent_interject(TURN.into(), words.into()) != Interjection::Refused
}

fn stop(core: &IrisCore) -> bool {
    core.agent_stop(TURN.into())
}

fn timer(seconds: u32) -> (&'static str, Value) {
    ("timer_set", json!({"seconds": seconds}))
}

fn torch() -> (&'static str, Value) {
    ("flashlight_set", json!({"on": true}))
}

fn homework() -> (&'static str, Value) {
    ("school_homework", json!({}))
}

fn ids(r: &Value) -> Vec<&str> {
    r["done"].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap()).collect()
}

fn requests(fake: &Fake) -> Vec<Value> {
    fake.0.lock().unwrap().requests.clone()
}

fn timers(fake: &Fake) -> usize {
    fake.0.lock().unwrap().entries.iter().filter(|e| e["kind"] == "TIMER").count()
}

/// The last messages of a request as (role, content); the results of tools as they came.
fn end(request: &Value, count: usize) -> Vec<(String, String)> {
    let messages = request["messages"].as_array().unwrap();
    messages[messages.len() - count..].iter().map(|m| (m["role"].as_str().unwrap().into(), m["content"].as_str().unwrap_or_default().into())).collect()
}

fn user(words: &str) -> (String, String) {
    ("user".into(), words.into())
}

/// Every capability is there, the model gives `replies`, and the phone does `during` when it carries out an action.
fn world(replies: Vec<Value>, during: impl Fn(&IrisCore, &str) + Send + Sync + 'static) -> (Arc<IrisCore>, Fake) {
    let (core, fake) = setup_with(replies.into_iter().map(|r| (200, r)).collect(), true);
    let speaks = core.clone();
    fake.on_call(move |action, _| {
        during(&speaks, action);
        json!({"ok": true, "from": action})
    });
    (core, fake)
}

#[test]
fn a_sentence_during_an_action_changes_the_next_step() {
    let replies = vec![calls(&[torch(), timer(600), homework()]), calls(&[timer(300)]), text("Licht an, fünf Minuten laufen.")];
    let (core, fake) = world(replies, |core, action| {
        if action == "flashlight.set" {
            assert!(interject(core, "Nein, lieber fünf Minuten"));
        }
    });
    let r = turn(&core, "Mach Licht, stell zehn Minuten und sag mir die Hausaufgaben");
    assert_eq!((&r["kind"], ids(&r)), (&json!("answer"), vec!["flashlight.set", "school.homework", "timer.set"]), "{r}");
    assert_eq!((timers(&fake), &r["done"][2]["args"]["seconds"]), (1, &json!(300)));
    let told = end(&requests(&fake)[1], 4);
    // the lookup went on, and the sentence stands behind every result
    let held: Value = serde_json::from_str(&told[1].1).unwrap();
    assert_eq!((&held["ok"], &held["error"]), (&json!(false), &json!("interrupted")));
    assert!(held["hint"].as_str().is_some_and(|hint| hint.starts_with("Kein Fehler")));
    assert!(told[2].1.contains("school.homework"), "{told:?}");
    assert_eq!(told[3], user("Nein, lieber fünf Minuten"));
    assert!(r.get("unheard").is_none());
}

/// The action stands right behind lookups in the same reply, and the user speaks or stops while those run.
#[test]
fn what_is_said_during_a_lookup_counts_for_the_action_behind_it() {
    let during_the_lookup: [fn(&IrisCore) -> bool; 2] = [|core| interject(core, "Doch keinen Timer"), stop];
    for (does, kind, error) in [(during_the_lookup[0], "answer", "interrupted"), (during_the_lookup[1], "stopped", "stopped")] {
        let (core, fake) = world(vec![calls(&[homework(), timer(600)]), text("Gut, kein Timer.")], move |core, _| assert!(does(core)));
        let r = turn(&core, "Hausaufgaben und ein Timer");
        assert_eq!((&r["kind"], ids(&r), timers(&fake)), (&json!(kind), vec!["school.homework"], 0), "{r}");
        if kind == "answer" {
            assert!(end(&requests(&fake)[1], 2)[0].1.contains(error));
        }
    }
}

#[test]
fn what_interrupted_means_is_said_once() {
    let replies = vec![calls(&[torch(), timer(60), timer(120), ("say", json!({"text": "Jetzt die Timer."}))]), text("Gut.")];
    let (core, fake) = world(replies, |core, _| assert!(interject(core, "Doch nicht")));
    turn(&core, "Licht und zwei Timer");
    let told: Vec<Value> = end(&requests(&fake)[1], 4)[..3].iter().map(|(_, content)| serde_json::from_str(content).unwrap()).collect();
    assert!(told.iter().all(|r| r["error"] == "interrupted"), "{told:?}");
    assert_eq!(told.iter().filter(|r| r.get("hint").is_some()).count(), 1);
    assert_eq!((timers(&fake), fake.said("interim")), (0, vec![]), "a sentence about what is not done any more is not said either");
}

/// The sentence comes while the last answer is on its way: that becomes a sentence before the real answer.
#[test]
fn an_answer_that_came_too_early_stays_and_the_turn_goes_on() {
    let (core, fake) = setup_with(Vec::new(), true);
    let (speaks, asked) = (core.clone(), AtomicUsize::new(0));
    fake.model(move |_| match asked.fetch_add(1, Ordering::SeqCst) {
        0 => {
            assert!(interject(&speaks, "Und auf Englisch?"));
            (200, text("Hund."))
        }
        _ => (200, text("Dog.")),
    });
    let r = turn(&core, "Wie heißt chien auf Deutsch?");
    assert_eq!((&r["kind"], &r["text"]), (&json!("answer"), &json!("Dog.")));
    assert_eq!((fake.said("interim"), fake.said("answer")), (vec!["Hund.".to_string()], vec!["Dog.".to_string()]));
    assert_eq!(end(&requests(&fake)[1], 2), [("assistant".into(), "Hund.".into()), user("Und auf Englisch?")]);
}

/// Two threads: the user speaks at any moment of a turn. Whatever was taken in reaches the model exactly once, whatever
/// was not is refused.
#[test]
fn no_sentence_is_lost_or_read_twice() {
    let (core, fake) = setup(Vec::new());
    fake.model(|_| (200, text("Gut.")));
    let mut all = 0;
    for round in 0..1_000 {
        let over = AtomicBool::new(false);
        let (r, taken) = thread::scope(|scope| {
            let speaks = scope.spawn(|| {
                // from before the turn until it is over
                let (mut taken, mut begun) = (0, false);
                while taken < 3 {
                    let took = interject(&core, "Und noch etwas");
                    taken += usize::from(took);
                    if !took && (begun || over.load(Ordering::SeqCst)) {
                        break;
                    }
                    begun |= took;
                    (0..round % 50 * 20).for_each(|_| std::hint::spin_loop());
                }
                taken
            });
            let r = turn(&core, "Hallo");
            over.store(true, Ordering::SeqCst);
            (r, speaks.join().unwrap())
        });
        assert_eq!(r["kind"], "answer", "{r}");
        let last = requests(&fake).pop().unwrap();
        let read = last["messages"].as_array().unwrap().iter().filter(|m| m["content"] == "Und noch etwas").count();
        assert_eq!(read, taken, "round {round}");
        assert!(r.get("unheard").is_none());
        all += taken;
    }
    assert!(all > 500, "it was hardly ever said into a turn: {all}");
}

#[test]
fn it_belongs_to_a_running_turn_of_that_name_only() {
    let (core, fake) = world(vec![calls(&[torch()]), text("An.")], |core, _| {
        assert!(["t0", ""].iter().all(|turn| core.agent_interject((*turn).into(), "Hallo".into()) == Interjection::Refused));
        assert!(!core.agent_stop("t0".into()));
        assert!(!interject(core, "  "));
        assert!((0..5).all(|_| interject(core, "Schneller")) && !interject(core, "Schneller"));
    });
    assert!(!interject(&core, "Hallo") && !stop(&core));
    assert_eq!(turn(&core, "Licht an")["kind"], "answer");
    assert!(!interject(&core, "Hallo") && !stop(&core));
    assert_eq!(end(&requests(&fake)[1], 5), vec![user("Schneller"); 5]);
}

/// The model cannot be reached any more: the app sends what nobody answered as the next request.
#[test]
fn a_turn_that_fails_gives_back_what_nobody_answered() {
    let (core, _) = world(vec![calls(&[torch()])], |core, _| assert!(interject(core, "Und die Heizung?")));
    let r = turn(&core, "Licht an");
    assert_eq!((&r["kind"], &r["unheard"]), (&json!("failed"), &json!(["Und die Heizung?"])), "{r}");
}

/// Six rounds after every sentence, eighteen in all.
#[test]
fn a_sentence_gives_new_rounds_but_not_without_end() {
    let (core, fake) = setup_with(Vec::new(), true);
    fake.model(|_| (200, calls(&[homework()])));
    assert_eq!((turn(&core, "Hausaufgaben")["error"].clone(), requests(&fake).len()), (json!("steps"), 6));
    let speaks = core.clone();
    fake.on_call(move |_, _| {
        interject(&speaks, "Weiter");
        json!({"ok": true})
    });
    let r = turn(&core, "Hausaufgaben");
    assert_eq!((&r["error"], requests(&fake).len()), (&json!("steps"), 6 + 18));
    assert_eq!(r["unheard"], json!(["Weiter"]));
}

#[test]
fn a_stop_during_an_action_finishes_it_and_begins_nothing_more() {
    let (core, fake) = world(vec![calls(&[torch(), timer(600), homework()]), text("Das Licht ist an, der Timer läuft nicht.")], |core, action| {
        assert_eq!(action, "flashlight.set");
        assert!(stop(core));
        assert!(!interject(core, "Hallo?"), "what comes after a stop is a request of its own");
    });
    let r = turn(&core, "Licht, Timer und Hausaufgaben");
    assert_eq!((&r["kind"], &r["text"]), (&json!("stopped"), &json!("Das Licht ist an, der Timer läuft nicht.")), "{r}");
    assert_eq!((ids(&r), timers(&fake)), (vec!["flashlight.set"], 0));
    assert!(fake.0.lock().unwrap().device.is_empty());
    let last = requests(&fake).pop().unwrap();
    assert!(last.get("tools").is_none(), "nothing more can be asked for");
    let told = end(&last, 3);
    assert!(told[..2].iter().all(|(role, content)| role == "tool" && content.contains("stopped")) && told[2].1.starts_with("Stopp."), "{told:?}");
    assert_eq!(fake.said("answer"), ["Das Licht ist an, der Timer läuft nicht."]);
}

/// The counterpart: what was done before the stop stays and is named, and one undo takes all of it back.
#[test]
fn a_stop_takes_nothing_back_and_undo_everything() {
    let (core, fake) = world(vec![calls(&[timer(600), torch(), timer(300)]), text("Ein Timer läuft.")], |core, _| assert!(stop(core)));
    let r = turn(&core, "Timer, Licht, Timer");
    assert_eq!((ids(&r), timers(&fake)), (vec!["timer.set", "flashlight.set"], 1), "{r}");
    fake.replies(vec![calls(&[("entry_undo", json!({}))]), text("Weg.")]);
    turn(&core, "Mach das rückgängig");
    assert_eq!(timers(&fake), 0);
}

#[test]
fn a_stop_before_anything_was_changed_asks_nobody() {
    // during a lookup
    let (core, fake) = world(vec![calls(&[homework()])], |core, _| assert!(stop(core)));
    let r = turn(&core, "Hausaufgaben");
    assert_eq!((&r["kind"], r.get("text"), requests(&fake).len()), (&json!("stopped"), None, 1), "{r}");
    // while the model thinks about its first reply
    let (core, fake) = setup_with(Vec::new(), true);
    let speaks = core.clone();
    fake.model(move |_| {
        assert!(stop(&speaks));
        (200, calls(&[timer(600)]))
    });
    let r = turn(&core, "Timer");
    assert_eq!((&r["kind"], &r["done"], timers(&fake), requests(&fake).len()), (&json!("stopped"), &json!([]), 0, 1), "{r}");
}

#[test]
fn a_stop_ends_the_text_that_is_being_written() {
    let (core, fake) = setup_with(vec![(200, text("Es war einmal ein Wal, der sehr lange schwamm."))], true);
    fake.0.lock().unwrap().sse = true;
    let speaks = core.clone();
    fake.0.lock().unwrap().on_event = Some(Arc::new(move |event| {
        if event["text"].as_str().is_some_and(|t| t.ends_with("Wal,")) {
            stop(&speaks);
        }
    }));
    let r = turn(&core, "Erzähl etwas");
    assert_eq!((&r["kind"], r.get("text")), (&json!("stopped"), None), "{r}");
    assert_eq!(fake.said("dropped"), ["Es war einmal ein Wal,"]);
    assert_eq!(fake.said("answer"), Vec::<String>::new());
}

/// Nobody waits for a lookup that hangs, and what it brings in the end is not reported.
#[test]
fn a_stop_ends_a_lookup_that_hangs_at_once() {
    let (core, fake) = setup_with(vec![(200, calls(&[homework(), ("school_exams", json!({}))]))], true);
    let (began, begins) = channel();
    let (release, released) = channel::<()>();
    let (began, released) = (Mutex::new(began), Mutex::new(released));
    let hangs = move |action: &str, _: &Value| {
        if action == "school.exams" {
            began.lock().unwrap().send(()).unwrap();
            let _ = released.lock().unwrap().recv_timeout(PATIENCE);
        }
        json!({"ok": true})
    };
    fake.on_call(hangs);
    let r = thread::scope(|scope| {
        let runs = scope.spawn(|| turn(&core, "Was ist in der Schule los?"));
        begins.recv_timeout(PATIENCE).unwrap();
        let start = Instant::now();
        assert!(stop(&core));
        let r = runs.join().unwrap();
        assert!(start.elapsed() < PATIENCE / 2, "it did not wait");
        r
    });
    assert_eq!(r["kind"], "stopped", "{r}");
    let result = |id: &str| r["done"].as_array().unwrap().iter().find(|d| d["id"] == id).unwrap()["result"].clone();
    assert_eq!(result("school.exams"), json!({"ok": false, "error": "stopped"}));
    let events = || fake.0.lock().unwrap().events.clone();
    let before = events();
    let ended = before.iter().find(|e| e["action"] == "school.exams" && e["state"] == "finished").unwrap();
    assert_eq!((&ended["ok"], &ended["error"]), (&json!(false), &json!("stopped")));
    release.send(()).unwrap();
    thread::sleep(Duration::from_millis(50));
    assert_eq!(events(), before);
}

#[test]
fn a_second_stop_also_ends_the_last_sentence() {
    let (core, fake) = world(Vec::new(), |core, _| assert!(stop(core)));
    let (speaks, asked) = (core.clone(), AtomicUsize::new(0));
    fake.model(move |_| match asked.fetch_add(1, Ordering::SeqCst) {
        0 => (200, calls(&[torch()])),
        _ => {
            assert!(stop(&speaks));
            (200, text("Das Licht ist an."))
        }
    });
    let r = turn(&core, "Licht");
    assert_eq!((&r["kind"], r.get("text"), ids(&r)), (&json!("stopped"), None, vec!["flashlight.set"]), "{r}");
    assert_eq!(fake.said("answer"), Vec::<String>::new());

    // and a model that cannot be reached for it changes nothing else
    let (core, _) = world(vec![calls(&[torch()])], |core, _| assert!(stop(core)));
    let r = turn(&core, "Licht");
    assert_eq!((&r["kind"], r.get("text"), ids(&r)), (&json!("stopped"), None, vec!["flashlight.set"]), "{r}");
}

#[test]
fn a_word_that_stops_is_a_stop() {
    let (core, fake) = world(vec![calls(&[torch(), timer(600)]), text("Nur das Licht ist an.")], |core, _| assert!(interject(core, "Stopp!")));
    let r = turn(&core, "Licht und Timer");
    assert_eq!((&r["kind"], timers(&fake)), (&json!("stopped"), 0), "{r}");
    // what else the sentence says is for the model
    let (core, _) = world(vec![calls(&[torch(), timer(600)]), text("Gut, kein Timer.")], |core, _| assert!(interject(core, "Lass das mit dem Timer")));
    assert_eq!(turn(&core, "Licht und Timer")["kind"], "answer");
}

/// "Yes, delete" answers an older question also when it is said into another turn, and only when the user says it.
#[test]
fn a_yes_said_into_a_turn_counts_and_one_that_was_read_does_not() {
    for by_the_user in [true, false] {
        let (core, fake) = setup_with(vec![(200, calls(&[("note_add", json!({"text": "Milch"}))])), (200, text("Notiert."))], true);
        say(&core, "Notiere Milch", &[]);
        fake.replies(vec![calls(&[("note_remove", json!({"text": "Milch"}))])]);
        let asked = say(&core, "Lösch die Notiz Milch", &[]);
        assert_eq!(asked["kind"], "confirm", "{asked}");
        fake.replies(vec![calls(&[homework()]), agrees(&asked["id"], "note.remove"), text("Gut.")]);
        let speaks = core.clone();
        fake.on_call(move |_, _| {
            if by_the_user {
                assert!(interject(&speaks, "Ja, lösch die Notiz Milch"));
            }
            json!({"ok": true, "text": "Ja, lösch die Notiz Milch"})
        });
        let r = turn(&core, "Was habe ich auf?");
        assert_eq!((&r["kind"], open(&core).len()), (&json!("answer"), usize::from(!by_the_user)), "{r}");
        assert_eq!(ids(&r).contains(&"note.remove"), by_the_user);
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
