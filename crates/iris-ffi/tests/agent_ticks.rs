//! The tick works while Iris answers something else, and never twice: with threads, and a model that takes its time.
//! Invented examples.

mod common;

use common::*;
use iris_ffi::IrisCore;
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SLOW: &str = "Antworte Anna und erzähl mir etwas über Wale";
const MINUTE: i64 = 60_000;

/// The last thing the user said, when the model is asked right after it.
fn words(messages: &[Value]) -> Option<&str> {
    messages.last().filter(|m| m["role"] == "user").and_then(|m| m["content"].as_str())
}

fn sent(fake: &Fake) -> usize {
    fake.0.lock().unwrap().replies.len()
}

fn until(what: &str, is: impl Fn() -> bool) {
    let start = Instant::now();
    while !is() {
        assert!(start.elapsed() < Duration::from_secs(20), "waited too long: {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Iris has asked whether to answer Alex. The user then says [`SLOW`], and the model's reply to that takes until the
/// test gives it.
struct Slow {
    core: Arc<IrisCore>,
    fake: Fake,
    id: String,
    thinks: Mutex<Receiver<()>>,
    reply: Sender<(u16, Value)>,
}

impl Slow {
    fn new() -> Self {
        let (core, fake) = setup(vec![(200, calls(&[("notification_reply", json!({"message": "Ja.", "from": "Alex"}))]))]);
        let id = say(&core, "Antworte Alex mit Ja", &[])["id"].as_str().unwrap().to_string();
        let ((began, thinks), (reply, replies)) = (channel(), channel());
        let (began, replies) = (Mutex::new(began), Mutex::new(replies));
        fake.model(move |messages| {
            if words(messages) == Some(SLOW) {
                began.lock().unwrap().send(()).unwrap();
                return replies.lock().unwrap().recv_timeout(Duration::from_secs(20)).expect("the test gives the reply");
            }
            (200, text("Gut."))
        });
        Self { core, fake, id, thinks: Mutex::new(thinks), reply }
    }

    /// Runs `meanwhile` while the model thinks; its value and the result of the turn.
    fn during<'a, T>(&'a self, meanwhile: impl FnOnce(&'a Self) -> T) -> (T, Value) {
        thread::scope(|scope| {
            let turn = scope.spawn(|| say(&self.core, SLOW, &[]));
            self.thinks.lock().unwrap().recv_timeout(Duration::from_secs(20)).unwrap();
            let value = meanwhile(self);
            (value, turn.join().unwrap())
        })
    }

    /// The user ticks in a thread of its own, and it has been noted.
    fn tick<'s, 'a: 's>(&'a self, scope: &'s thread::Scope<'s, 'a>) -> thread::ScopedJoinHandle<'s, Value> {
        let tick = scope.spawn(|| decide(&self.core, &self.id, true));
        until("the tick is noted", || open(&self.core).iter().any(|q| q["confirmed"] == true));
        tick
    }

    fn goes_on(&self, reply: Value) {
        self.reply.send((200, reply)).unwrap();
    }
}

#[test]
fn a_tick_during_a_turn_is_carried_out_once_right_after_it() {
    let slow = Slow::new();
    thread::scope(|scope| {
        let (tick, turn) = slow.during(|s| {
            let tick = s.tick(scope);
            assert_eq!(sent(&s.fake), 0, "not beside the running turn");
            // a second tick does not wait and does nothing; a no comes too late
            assert_eq!(decide(&s.core, &s.id, true)["error"], "not_found");
            assert_eq!(decide(&s.core, &s.id, false)["error"], "already_confirmed");
            assert!(s.core.agent_cancel(s.id.clone()).contains("already_confirmed"));
            s.goes_on(text("Wale singen."));
            tick
        });
        assert_eq!(turn["text"], "Wale singen.");
        let r = tick.join().unwrap();
        assert_eq!((&r["kind"], &r["done"][0]["id"], &r["open"]), (&json!("answer"), &json!("notification.reply"), &json!([])), "{r}");
    });
    assert_eq!(sent(&slow.fake), 1);
}

#[test]
fn the_running_turn_cannot_decide_about_what_was_ticked() {
    let slow = Slow::new();
    thread::scope(|scope| {
        let (tick, _) = slow.during(|s| {
            let tick = s.tick(scope);
            s.goes_on(agrees(&json!(s.id), "notification_reply"));
            tick
        });
        assert_eq!(tick.join().unwrap()["kind"], "answer");
    });
    assert_eq!(sent(&slow.fake), 1);
    let requests = json!(slow.fake.0.lock().unwrap().requests).to_string();
    assert!(requests.contains("already_confirmed"));
}

#[test]
fn a_no_during_a_turn_closes_it_at_once() {
    for cancel in [false, true] {
        let slow = Slow::new();
        thread::scope(|scope| {
            let (no, _) = slow.during(|s| {
                let no = scope.spawn(|| if cancel { serde_json::from_str(&s.core.agent_cancel(s.id.clone())).unwrap() } else { decide(&s.core, &s.id, false) });
                until("it is closed", || open(&s.core).is_empty());
                // the model takes the user's words for a yes all the same
                s.goes_on(agrees(&json!(s.id), "notification_reply"));
                no
            });
            let no: Value = no.join().unwrap();
            assert_eq!(no["kind"], if cancel { "cancelled" } else { "answer" }, "{no}");
        });
        assert_eq!(sent(&slow.fake), 0);
        let read = json!(slow.fake.0.lock().unwrap().requests).to_string();
        assert_eq!((read.contains("not_found"), read.contains("declined")), (true, !cancel));
    }
}

#[test]
fn a_no_during_a_turn_that_ends_with_a_question_leaves_that_one_unasked() {
    let slow = Slow::new();
    slow.fake.0.lock().unwrap().notices.push(notice("k2", "Messenger", "Anna"));
    thread::scope(|scope| {
        let (no, turn) = slow.during(|s| {
            let no = scope.spawn(|| decide(&s.core, &s.id, false));
            until("it is closed", || open(&s.core).is_empty());
            s.goes_on(calls(&[("notification_reply", json!({"message": "Nein.", "from": "Anna"}))]));
            no
        });
        assert_eq!((&turn["kind"], &turn["args"]["from"]), (&json!("confirm"), &json!("Anna")));
        assert_eq!(no.join().unwrap()["kind"], "answer");
    });
    let open = open(&slow.core);
    assert_eq!((open.len(), &open[0]["args"]["from"], &open[0]["asked"]), (1, &json!("Anna"), &json!(false)), "Iris has answered the no since");
}

#[test]
fn the_moment_of_the_tick_counts_not_that_of_the_action() {
    let slow = Slow::new();
    let later = |ms: i64| slow.fake.0.lock().unwrap().later = ms;
    thread::scope(|scope| {
        let (tick, _) = slow.during(|s| {
            later(10 * MINUTE - 1);
            let tick = s.tick(scope);
            later(30 * MINUTE);
            s.goes_on(text("Wale singen."));
            tick
        });
        assert_eq!(tick.join().unwrap()["done"][0]["id"], "notification.reply");
    });
    assert_eq!(sent(&slow.fake), 1);

    let slow = Slow::new();
    let (late, _) = slow.during(|s| {
        s.fake.0.lock().unwrap().later = 10 * MINUTE;
        let late = decide(&s.core, &s.id, true);
        s.goes_on(text("Wale singen."));
        late
    });
    assert_eq!((&late["error"], sent(&slow.fake)), (&json!("expired"), 0));
}

#[test]
fn a_ticked_action_goes_before_the_sentence_that_breaks_off_the_turn() {
    const NEXT: &str = "Lass die Wale";
    let slow = Slow::new();
    thread::scope(|scope| {
        let ((tick, next), turn) = slow.during(|s| {
            let tick = s.tick(scope);
            let next = scope.spawn(|| say(&s.core, NEXT, &[]));
            // the app has the running request stopped for the new sentence, which would have the time to overtake
            thread::sleep(Duration::from_millis(30));
            s.reply.send((499, Value::Null)).unwrap();
            (tick, next)
        });
        assert_eq!((&turn["kind"], &turn["error"], &turn["open"][0]["confirmed"]), (&json!("failed"), &json!("cancelled"), &json!(true)), "{turn}");
        assert_eq!(tick.join().unwrap()["kind"], "answer");
        assert_eq!(next.join().unwrap()["open"], json!([]));
    });
    assert_eq!(sent(&slow.fake), 1);
    let w = slow.fake.0.lock().unwrap();
    let last: Vec<&str> = w.requests.iter().map(|r| r["messages"].as_array().unwrap().last().unwrap()["role"].as_str().unwrap()).collect();
    assert_eq!(last, ["user", "user", "tool", "user"], "the question, the slow turn, the action, the new sentence");
    assert!(!w.requests[3]["messages"][0]["content"].as_str().unwrap().contains(&slow.id), "nothing is open any more");
}

#[test]
fn the_tick_and_a_spoken_yes_together_never_send_twice() {
    const YES: &str = "Ja, an Alex senden";
    let (core, fake) = setup(vec![]);
    let id = Arc::new(Mutex::new(String::new()));
    let asked = id.clone();
    fake.model(move |messages| {
        let reply = match words(messages) {
            Some(YES) => agrees(&json!(*asked.lock().unwrap()), "notification_reply"),
            Some(_) => calls(&[("notification_reply", json!({"message": "Ja.", "from": "Alex"}))]),
            None => text("Gut."),
        };
        (200, reply)
    });
    let mut by_tick = 0;
    for run in 0..1000 {
        let q = say(&core, "Antworte Alex mit Ja", &[])["id"].as_str().unwrap().to_string();
        id.lock().unwrap().clone_from(&q);
        let (tick, turn) = thread::scope(|scope| {
            let tick = scope.spawn(|| {
                // from "before the sentence" to "after it", in small steps
                thread::sleep(Duration::from_micros(run % 100 * 100));
                decide(&core, &q, true)
            });
            let turn = say(&core, YES, &[]);
            (tick.join().unwrap(), turn)
        });
        let did = |r: &Value| r["done"].as_array().is_some_and(|d| d.len() == 1);
        assert!(did(&tick) != did(&turn), "{run}: {tick}\n{turn}");
        assert_eq!(sent(&fake) as u64, run + 1, "{run}: {tick}\n{turn}");
        assert!(open(&core).is_empty());
        by_tick += usize::from(did(&tick));
        fake.0.lock().unwrap().requests.clear();
    }
    println!("carried out by the tick: {by_tick} of 1000");
}
