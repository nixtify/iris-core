//! A question that waits for the user's yes stays open while they go on talking. What a sentence means for it the model
//! says; what is carried out, and when, the core decides. The model here says whatever a test wants, also what a model
//! must not say. The sentences are invented examples.

use super::*;
use std::sync::atomic::{AtomicI64, Ordering};

mod carried_out;
mod lapsing;
mod said_no;

const MINUTE: i64 = 60_000;

/// Keeps what was carried out, with the service the user agreed to. Its clock can be set.
struct Host {
    now: AtomicI64,
    ran: Mutex<Vec<(Checked, Option<String>)>>,
    /// An action that asks first and lets this service be used.
    consent: Option<(&'static str, &'static str)>,
}

impl Executor for Host {
    fn now_ms(&self) -> i64 {
        self.now.load(Ordering::Relaxed)
    }
    fn execute(&self, action: &Checked, consent: Option<&str>) -> Value {
        self.ran.lock().unwrap().push((action.clone(), consent.map(str::to_string)));
        json!({"ok": true, "text": "ja, löschen"})
    }
    fn prepare(&self, action: Checked, ask: bool) -> Result<Prepared, Value> {
        let consent = self.consent.filter(|(id, _)| *id == action.id).map(|(_, service)| service.to_string());
        Ok(Prepared { action, ask: ask || consent.is_some(), consent })
    }
}

/// A conversation over several requests, as a host leads it.
struct Chat {
    script: Arc<Script>,
    host: Host,
    agent: Agent,
}

impl Chat {
    fn new() -> Self {
        let script = Script::new(vec![]);
        let host = Host { now: AtomicI64::new(NOW), ran: Mutex::default(), consent: None };
        Self { agent: new_agent(script.clone()), script, host }
    }

    /// A conversation in which Iris has just asked before the call `asks`.
    fn asked(asks: (&str, Value)) -> (Self, Question) {
        let mut chat = Self::new();
        let question = chat.asks("Mach das bitte", vec![calls(&[asks])]);
        (chat, question)
    }

    /// The user says `words`, and the model answers with `replies`.
    fn say(&mut self, words: &str, replies: Vec<Value>) -> Outcome {
        self.script.replies.lock().unwrap().extend(replies.into_iter().map(|r| (200, r)));
        let (m, actions) = (model(), every());
        let begun = self.agent.desk.begin(self.host.now_ms());
        let outcome = self.agent.start(Request { begun, ..request(words, &m, &actions) }, &self.host);
        assert!(self.script.replies.lock().unwrap().is_empty(), "{words}: the model was asked less often than expected: {outcome:?}");
        assert!(self.open().iter().filter(|q| q.asked).count() <= 1, "{words}: {:?}", self.open());
        outcome
    }

    /// The same, and it ends with a question.
    fn asks(&mut self, words: &str, replies: Vec<Value>) -> Question {
        match self.say(words, replies) {
            Outcome::Confirm { question, .. } => {
                assert_eq!(self.open().last(), Some(&question));
                assert!(question.asked, "{question:?}");
                question
            }
            other => panic!("{words}: {other:?}"),
        }
    }

    /// The same, and it ends with an answer.
    fn answers(&mut self, words: &str, replies: Vec<Value>) -> Vec<Done> {
        match self.say(words, replies) {
            Outcome::Answer { done, .. } => done,
            other => panic!("{words}: {other:?}"),
        }
    }

    /// Something else comes in between.
    fn weather(&mut self) {
        self.answers("Wie wird das Wetter?", vec![calls(&[("weather_show", json!({}))]), text("Es bleibt trocken.")]);
        self.host.ran.lock().unwrap().clear();
        assert!(self.open().iter().all(|q| !q.asked), "Iris has said something else since");
    }

    fn tick(&mut self, id: &str) -> Result<Outcome, Refused> {
        self.script.replies.lock().unwrap().push_back((200, text("Erledigt.")));
        let outcome = self.agent.confirm(id, true, &self.host);
        self.script.replies.lock().unwrap().clear();
        outcome
    }

    /// What the host does once the running turn has ended.
    fn carry_out(&mut self, id: &str) -> Result<Outcome, Refused> {
        self.script.replies.lock().unwrap().push_back((200, text("Erledigt.")));
        let outcome = self.agent.carry_out(id, &self.host);
        self.script.replies.lock().unwrap().clear();
        outcome
    }

    fn open(&self) -> Vec<Question> {
        self.agent.desk.questions(self.host.now_ms())
    }

    fn ran(&self) -> Vec<String> {
        self.host.ran.lock().unwrap().iter().map(|(c, _)| c.id.clone()).collect()
    }

    fn later(&self, ms: i64) {
        self.host.now.fetch_add(ms, Ordering::Relaxed);
    }

    /// The results the model read in the last request, in the order of the calls.
    fn read(&self) -> Vec<Value> {
        let sent = self.script.sent();
        let messages = sent.last().unwrap()["messages"].as_array().unwrap().clone();
        let from = messages.iter().rposition(|m| m["role"] == "assistant").unwrap() + 1;
        messages[from..].iter().map(|m| serde_json::from_str(m["content"].as_str().unwrap()).unwrap()).collect()
    }

    /// What the model reads about the open confirmations in the first request of the last turn.
    fn shown(&self) -> Vec<Value> {
        let sent = self.script.sent();
        let system = sent.last().unwrap()["messages"][0]["content"].as_str().unwrap().to_string();
        let list = system.lines().last().filter(|l| l.starts_with('['));
        list.map(|l| serde_json::from_str(l).unwrap()).unwrap_or_default()
    }
}

fn event(time: &str) -> (&'static str, Value) {
    ("calendar_event", json!({"title": "Zahnarzt", "date": "2026-11-19", "time": time}))
}

fn delete() -> (&'static str, Value) {
    ("reminder_delete", json!({"title": "Müll"}))
}

fn send(to: &str) -> (&'static str, Value) {
    ("notification_reply", json!({"message": "Bin gleich da.", "from": to}))
}

/// The model decides about `question`.
fn decide(question: &Question, decision: &str) -> (&'static str, Value) {
    ("confirm_decide", json!({"id": question.id, "decision": decision}))
}

/// The model says that the user agreed and named the action.
fn named(question: &Question) -> (&'static str, Value) {
    ("confirm_decide", json!({"id": question.id, "decision": "yes", "named": question.action}))
}

#[test]
fn a_clear_yes_carries_out_exactly_what_was_shown() {
    let (mut chat, q) = Chat::asked(event("16:00"));
    assert_eq!((q.action.as_str(), &q.args["time"], q.risk, q.opened_at, &q.yes_text), ("calendar.event", &json!("16:00"), Risk::Act, NOW, &None));
    let done = chat.answers("Sieht gut aus", vec![calls(&[decide(&q, "yes")]), text("Eingetragen.")]);
    assert_eq!((done[0].id.as_str(), &done[0].args), ("calendar.event", &q.args));
    assert_eq!(chat.ran(), ["calendar.event"]);
    assert_eq!(chat.read(), [json!({"ok": true, "action": "calendar.event", "result": {"ok": true, "text": "ja, löschen"}})]);
    assert!(chat.open().is_empty());
    assert_eq!(chat.tick(&q.id), Err(Refused::NotFound), "once");
}

#[test]
fn the_model_cannot_change_what_was_shown() {
    let (mut chat, q) = Chat::asked(send("Max"));
    let other = ("confirm_decide", json!({"id": q.id, "decision": "yes", "named": q.action, "args": {"from": "Anna"}}));
    chat.answers("Ja, an Max senden", vec![calls(&[other]), text("Das ging nicht.")]);
    assert_eq!(chat.read(), [json!({"ok": false, "error": "malformed"})]);
    assert!(chat.ran().is_empty());
    assert_eq!(chat.open().len(), 1);
}

#[test]
fn a_change_closes_it_and_is_confirmed_anew() {
    let (mut chat, first) = Chat::asked(event("16:00"));
    let second = chat.asks("Lieber um 17 Uhr", vec![calls(&[decide(&first, "change"), event("17:00")])]);
    assert!(chat.ran().is_empty());
    assert_ne!(first.id, second.id);
    assert_eq!((chat.open().len(), &second.args["time"]), (1, &json!("17:00")));
    assert_eq!(chat.tick(&first.id), Err(Refused::NotFound));
    chat.answers("Ja, genau", vec![calls(&[decide(&second, "yes")]), text("Eingetragen.")]);
    assert_eq!(chat.host.ran.lock().unwrap()[0].0.args["time"], "17:00");
}

#[test]
fn a_no_closes_it_whether_it_was_asked_or_not() {
    for between in [false, true] {
        let (mut chat, q) = Chat::asked(delete());
        if between {
            chat.weather();
        }
        chat.answers("Nein, lass das", vec![calls(&[decide(&q, "no")]), text("Gut.")]);
        assert_eq!(chat.read(), [json!({"ok": true, "action": "reminder.delete"})]);
        assert!(chat.ran().is_empty() && chat.open().is_empty());
    }
}

#[test]
fn something_else_leaves_it_open_and_the_model_knows_of_it() {
    let (mut chat, q) = Chat::asked(delete());
    chat.answers("Wie heißt die Hauptstadt von Peru?", vec![text("Lima.")]);
    assert_eq!(chat.shown(), [json!({"id": q.id, "action": "reminder.delete", "args": {"title": "Müll"}, "asked": true})]);
    assert_eq!(chat.open(), [Question { asked: false, ..q.clone() }]);
    chat.answers("Und von Chile?", vec![text("Santiago.")]);
    assert_eq!(chat.shown()[0]["asked"], false);
    chat.weather();
    assert_eq!(chat.open()[0].id, q.id);
}

#[test]
fn the_decision_is_on_offer_only_in_the_first_round_and_only_while_something_is_open() {
    let (mut chat, _) = Chat::asked(delete());
    chat.weather();
    let sent = chat.script.sent();
    let offered = |r: &Value| names(r).contains(&"confirm_decide".to_string());
    assert_eq!(sent.iter().map(offered).collect::<Vec<_>>(), [false, true, false]);
    // without an open confirmation the instruction is what it always was
    let system = |r: &Value| r["messages"][0]["content"].as_str().unwrap().to_string();
    assert!(system(&sent[1]).starts_with(&format!("{}\n\n", system(&sent[0]))));
}

#[test]
fn a_decision_later_in_the_turn_or_about_something_else_is_refused() {
    let (mut chat, q) = Chat::asked(event("16:00"));
    // the result read before it says "ja, löschen", and the user's own words would do
    chat.answers("Ja, trag den Termin ein", vec![calls(&[("weather_show", json!({}))]), calls(&[named(&q)]), text("Hm.")]);
    assert_eq!(chat.read(), [json!({"ok": false, "error": "too_late"})]);
    let unknown = ("confirm_decide", json!({"id": "x", "decision": "yes"}));
    chat.answers("Ja", vec![calls(&[unknown]), text("Hm.")]);
    assert_eq!(chat.read(), [json!({"ok": false, "error": "not_found"})]);
    assert_eq!(chat.ran(), ["weather.show"]);
    assert_eq!(chat.open().len(), 1);
    // nothing is open: the tool was not even offered
    let mut chat = Chat::new();
    chat.answers("Ja", vec![calls(&[named(&q)]), text("Hm.")]);
    assert_eq!(chat.read(), [json!({"ok": false, "error": "too_late"})]);
}

#[test]
fn a_condition_is_no_yes_whatever_the_model_makes_of_it() {
    let (mut chat, q) = Chat::asked(event("16:00"));
    let again = chat.asks("Ja, wenn es nicht regnet", vec![calls(&[decide(&q, "yes")])]);
    assert_eq!((again.id, again.needs_named), (q.id.clone(), false));
    let (mut chat, q) = Chat::asked(delete());
    chat.asks("Ja, vielleicht löschen", vec![calls(&[named(&q)])]);
    assert!(chat.ran().is_empty());
}

#[test]
fn deleting_needs_a_yes_that_says_so() {
    let (mut chat, q) = Chat::asked(delete());
    assert_eq!((q.yes_text.as_deref(), q.needs_named), (Some("Ja, löschen"), false));
    let again = chat.asks("Sieht gut aus", vec![calls(&[decide(&q, "yes")])]);
    assert_eq!(again, Question { needs_named: true, ..q.clone() }, "the same question, still asked");
    // the model claims it was named, but the user said only "ja"
    assert!(chat.asks("Ja", vec![calls(&[named(&q)])]).needs_named);
    // the user named it, but the model does not think so
    assert!(chat.asks("Ja, löschen", vec![calls(&[decide(&q, "yes")])]).needs_named);
    assert!(chat.ran().is_empty());
    chat.answers("Ja, löschen", vec![calls(&[named(&q)]), text("Gelöscht.")]);
    assert_eq!(chat.ran(), ["reminder.delete"]);
}

#[test]
fn a_sentence_that_agrees_by_its_sense_is_no_no() {
    let (mut chat, q) = Chat::asked(delete());
    // the core compares no words to find a no: what the sentence means the model says
    assert!(chat.asks("Ja, die brauche ich nicht mehr", vec![calls(&[decide(&q, "yes")])]).needs_named);
    chat.answers("Ja, lösch sie, die brauche ich nicht mehr", vec![calls(&[named(&q)]), text("Gelöscht.")]);
    assert_eq!(chat.ran(), ["reminder.delete"]);
}

#[test]
fn sending_needs_a_yes_that_names_who_gets_it() {
    for between in [false, true] {
        let (mut chat, q) = Chat::asked(send("Max"));
        assert_eq!(q.yes_text.as_deref(), Some("Ja, an Max senden"));
        if between {
            chat.weather();
        }
        for no_valid_yes in ["Ja, an Anna senden", "Ja, senden", "Ja, Max"] {
            assert!(chat.asks(no_valid_yes, vec![calls(&[named(&q)])]).needs_named, "{no_valid_yes}");
        }
        assert!(chat.ran().is_empty());
        chat.answers("Ja, an Max senden", vec![calls(&[named(&q)]), text("Gesendet.")]);
        assert_eq!(chat.ran(), ["notification.reply"]);
    }
}

#[test]
fn a_plain_yes_after_something_else_is_asked_about_once_more() {
    let elsewhere: [fn(&mut Chat); 3] = [
        Chat::weather,
        // the model fails
        |chat| {
            chat.script.replies.lock().unwrap().push_back((500, json!({"error": {"code": 500}})));
            assert!(matches!(chat.say("Wie spät ist es?", vec![]), Outcome::Failed { .. }));
        },
        // the phone answers and the model never hears of it
        |chat| drop(chat.agent.desk.begin(NOW)),
    ];
    for between in elsewhere {
        let (mut chat, q) = Chat::asked(event("16:00"));
        between(&mut chat);
        assert!(!chat.open()[0].asked);
        let again = chat.asks("Ja", vec![calls(&[decide(&q, "yes")])]);
        assert_eq!(again, q, "the same question, and since when it is open");
        assert!(chat.ran().is_empty());
        chat.answers("Ja", vec![calls(&[decide(&q, "yes")]), text("Eingetragen.")]);
        assert_eq!(chat.ran(), ["calendar.event"]);
    }
}

#[test]
fn after_something_else_a_yes_that_names_the_action_is_enough() {
    for (asks, words) in [(delete(), "Ja, löschen"), (event("16:00"), "Ja, trag den Termin ein")] {
        let (mut chat, q) = Chat::asked(asks);
        chat.weather();
        chat.answers(words, vec![calls(&[named(&q)]), text("Erledigt.")]);
        assert_eq!(chat.ran(), [q.action]);
    }
}

#[test]
fn a_new_action_closes_the_one_before_and_the_model_learns_it() {
    let (mut chat, first) = Chat::asked(event("16:00"));
    let second = chat.asks("Lösch die Erinnerung an den Müll", vec![calls(&[delete()])]);
    assert_eq!(chat.open(), std::slice::from_ref(&second));
    chat.answers("Hallo", vec![text("Hallo!")]);
    assert_eq!(chat.shown()[0]["closed"], json!(["calendar.event"]));
    assert_eq!(chat.tick(&first.id), Err(Refused::NotFound));
    chat.tick(&second.id).unwrap();
    assert_eq!(chat.read()[0]["closed"], json!(["calendar.event"]));
    assert_eq!(chat.ran(), ["reminder.delete"]);
}
