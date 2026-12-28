//! The kept conversation: what the app says to keep, what the chat reads again, and what the model is told of it.
//! Invented examples.

mod common;

use common::*;
use iris_ffi::{History, IrisCore};
use serde_json::{json, Value};
use std::sync::Arc;
use tempfile::TempDir;

struct Kept {
    core: Arc<IrisCore>,
    fake: Fake,
    history: Arc<History>,
    _dir: TempDir,
}

fn kept(answers: Vec<(u16, Value)>) -> Kept {
    let dir = tempfile::tempdir().unwrap();
    let (core, fake) = setup(answers);
    let history = History::open(dir.path().to_string_lossy().into_owned()).unwrap();
    core.set_history(history.clone());
    Kept { core, fake, history, _dir: dir }
}

impl Kept {
    fn apply(&self, request: Value) -> Value {
        serde_json::from_str(&self.history.apply(request.to_string())).unwrap()
    }

    fn query(&self, request: Value) -> Value {
        serde_json::from_str(&self.history.query(request.to_string())).unwrap()
    }

    fn asked(&self, text: &str, provider: &str) -> i64 {
        let provider = (!provider.is_empty()).then(|| json!({"kind": provider}));
        let said = self.apply(json!({"do": "asked", "text": text, "provider": provider}));
        assert_eq!(said["ok"], true, "{said}");
        said["place"].as_i64().unwrap()
    }

    fn answered(&self, to: i64, text: &str, more: Value) {
        let mut request = json!({"do": "answered", "to": to, "text": text, "by": "model"});
        request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let answered = self.apply(request);
        assert_eq!(answered["ok"], true, "{answered}");
    }

    /// The turn of the agent for the message at `said`.
    fn turn(&self, words: &str, said: i64) -> Value {
        let ignored = json!({"role": "user", "content": "from the app's own history"});
        say_with(&self.core, words, &[ignored], json!({"said": said}))
    }

    /// What the last request told the model of the conversation: everything between the instruction and the request.
    fn told(&self) -> Vec<String> {
        let requests = &self.fake.0.lock().unwrap().requests;
        let messages = requests.last().unwrap()["messages"].as_array().unwrap();
        messages[1..messages.len() - 1].iter().map(|m| m["content"].as_str().unwrap().to_string()).collect()
    }
}

#[test]
fn the_model_is_told_what_was_kept_and_no_more() {
    let k = kept(vec![(200, text("Gern."))]);
    let weather = k.asked("Wie wird das Wetter?", "open_router");
    k.answered(weather, "Sonnig.", json!({"informed": true, "marks": ["weather"]}));
    let call = k.asked("Was steht morgen an?", "");
    k.answered(call, "Um acht Sport bei Alex.", json!({"by": "phone", "action": "calendar.show", "marks": ["calendar"]}));
    let private = k.asked("Ruf Alex an", "");
    k.answered(private, "Ich rufe Alex an.", json!({"by": "phone", "action": "call.start", "local": true, "marks": ["call"]}));
    let failed = k.asked("Und übermorgen?", "open_router");
    k.answered(failed, "Ich erreiche niemanden.", json!({"failed": true}));
    let now = k.asked("Danke", "open_router");

    let result = k.turn("Danke", now);
    assert_eq!(result["kind"], "answer", "{result}");
    assert_eq!(result["history_marks"], json!(["calendar", "weather"]));
    let told = k.told();
    assert_eq!((told.len(), told[0].as_str(), told[1].as_str(), told[2].as_str()), (4, "Wie wird das Wetter?", "Sonnig.", "Was steht morgen an?"));
    // of the phone's answer the action, never the text
    assert!(told[3].contains("calendar.show") && !told[3].contains("Sport"), "{}", told[3]);
}

#[test]
fn what_was_said_into_a_turn_is_read_with_its_question() {
    let k = kept(vec![(200, text("Gern."))]);
    let private = k.asked("Ruf Alex an", "");
    assert_eq!(k.apply(json!({"do": "asked", "text": "Die Handynummer", "into": private}))["ok"], true);
    k.answered(private, "Ich rufe Alex an.", json!({"local": true}));
    let first = k.asked("Stell den Termin auf drei", "open_router");
    assert_eq!(k.apply(json!({"do": "asked", "text": "Nein, auf vier", "into": first}))["ok"], true);
    k.answered(first, "Er steht auf vier.", json!({}));
    let now = k.asked("Danke", "open_router");
    k.turn("Danke", now);
    assert_eq!(k.told(), ["Stell den Termin auf drei", "Nein, auf vier", "Er steht auf vier."]);
}

#[test]
fn another_provider_is_told_nothing_of_it() {
    let k = kept(vec![(200, text("Hallo Alex.")), (200, text("Das weiß ich nicht.")), (200, text("Weiß ich auch nicht."))]);
    let first = k.asked("Ich heiße Alex", "open_router");
    assert_eq!(k.turn("Ich heiße Alex", first)["kind"], "answer");
    k.answered(first, "Hallo Alex.", json!({}));
    let held = k.query(json!({"get": "talk_before"}))["talk"]["id"].clone();

    // the app names the provider of its settings, and the history begins a new conversation for it
    let next = k.asked("Wie heiße ich?", "venice");
    let venice = json!({"said": next, "settings": {"mode": "only_ai", "model": {"provider": {"kind": "venice"}, "model": "m"}, "thinking": "off"}});
    assert_eq!(say_with(&k.core, "Wie heiße ich?", &[], venice)["kind"], "answer");
    assert!(k.told().is_empty(), "{:?}", k.told());
    k.answered(next, "Das weiß ich nicht.", json!({}));
    assert_ne!(k.query(json!({"get": "talk_before"}))["talk"]["id"], held);

    // the app named none, so the conversation goes on; the turn itself may not tell another provider of it
    let last = k.asked("Und jetzt?", "");
    let result = k.turn("Und jetzt?", last);
    assert_eq!((&result["kind"], result.get("history_marks")), (&json!("answer"), None));
    assert!(k.told().is_empty(), "{:?}", k.told());
}

/// The settings changed between keeping the question and asking: what went to the second provider is read by nobody
/// else, however the app keeps it.
#[test]
fn a_line_that_went_elsewhere_after_all_is_not_told_to_the_first() {
    let k = kept((0..6).map(|_| (200, text("Gut."))).collect());
    let venice = |said: i64| json!({"said": said, "settings": {"mode": "only_ai", "model": {"provider": {"kind": "venice"}, "model": "m"}, "thinking": "off"}});
    let first = k.asked("Erstens", "open_router");
    assert_eq!(k.turn("Erstens", first)["provider"], json!({"kind": "open_router"}));
    k.answered(first, "Gut.", json!({}));
    // named no provider, or the old one, and then another is asked
    for (named, words) in [("", "Zweitens"), ("open_router", "Drittens")] {
        let said = k.asked(words, named);
        let result = say_with(&k.core, words, &[], venice(said));
        assert_eq!((&result["provider"], k.told().len()), (&json!({"kind": "venice"}), 0), "{result}");
        k.answered(said, "Nur dort.", json!({}));
    }
    // the answer to a tick: no turn named its message, the app says who wrote it
    let ticked = k.asked("Viertens", "open_router");
    k.answered(ticked, "Auch nur dort.", json!({"provider": {"kind": "venice"}}));
    let now = k.asked("Und jetzt?", "open_router");
    k.turn("Und jetzt?", now);
    assert_eq!(k.told(), ["Erstens", "Gut."]);
}

#[test]
fn without_a_file_the_conversation_goes_on_all_the_same() {
    let (core, fake) = setup(vec![(200, text("Gern."))]);
    let history = History::in_memory().unwrap();
    core.set_history(history.clone());
    let apply = |request: Value| -> Value { serde_json::from_str(&history.apply(request.to_string())).unwrap() };
    let first = apply(json!({"do": "asked", "text": "Hallo"}))["place"].as_i64().unwrap();
    apply(json!({"do": "answered", "to": first, "text": "Hallo!", "by": "model"}));
    let now = apply(json!({"do": "asked", "text": "Danke"}))["place"].clone();
    assert_eq!(say_with(&core, "Danke", &[], json!({"said": now}))["kind"], "answer");
    assert!(fake.0.lock().unwrap().requests[0].to_string().contains("Hallo!"));
}

/// An address the turn refuses may hold a key, and is not written down.
#[test]
fn an_address_that_is_refused_is_not_noted() {
    let k = kept(Vec::new());
    let provider = json!({"kind": "custom", "base_url": "https://name:geheim@example.org/v1"});
    let said = k.apply(json!({"do": "asked", "text": "Hallo", "provider": provider}))["place"].as_i64().unwrap();
    let settings = json!({"mode": "only_ai", "model": {"provider": provider, "model": "m"}, "thinking": "off"});
    assert_eq!(say_with(&k.core, "Hallo", &[], json!({"said": said, "settings": settings}))["kind"], "failed");
    for entry in std::fs::read_dir(k._dir.path()).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(!bytes.windows(6).any(|w| w == b"geheim"));
    }
}

#[test]
fn the_chat_reads_again_what_it_showed() {
    let k = kept(Vec::new());
    assert_eq!(k.query(json!({"get": "talk_before"})), json!({"ok": true, "talk": null}));
    let hidden = k.apply(json!({"do": "asked", "text": "Ja, zugestimmt", "hidden": true}));
    let (talk, ticked) = (hidden["talk"].as_str().unwrap().to_string(), hidden["place"].as_i64().unwrap());
    k.answered(ticked, "Erledigt.", json!({"by": "phone"}));
    let read = k.asked("Lies vor", "");
    k.answered(read, "Alex schreibt: bis gleich.", json!({"by": "phone", "action": "notification.read"}));

    let found = k.query(json!({"get": "talk_before", "place": null}))["talk"].clone();
    assert_eq!((found["id"].as_str(), found.get("title"), found["started_at"].is_i64()), (Some(talk.as_str()), None, true));
    assert_eq!(k.query(json!({"get": "talk", "id": talk}))["talk"], found);

    let page = k.query(json!({"get": "page", "talk": talk, "count": 2}));
    let lines: Vec<_> = page["messages"].as_array().unwrap().iter().map(|m| (m["by_user"].as_bool().unwrap(), m["text"].as_str().unwrap(), m["omitted"].as_str())).collect();
    // words of others are not kept
    assert_eq!(lines, [(true, "Lies vor", None), (false, "", Some("private"))]);
    assert_eq!(page["earlier"], true);
    let earlier = k.query(json!({"get": "page", "talk": talk, "before": read, "count": 9}));
    assert_eq!((earlier["messages"].as_array().unwrap().len(), &earlier["earlier"]), (1, &json!(false)));

    assert_eq!(k.apply(json!({"do": "delete", "talk": talk}))["ok"], true);
    assert_eq!(k.query(json!({"get": "talk", "id": talk})), json!({"ok": true, "talk": null}));
    assert_eq!(k.apply(json!({"do": "delete", "talk": talk}))["error"], "not_found");
    let again = k.asked("Hallo", "");
    assert_eq!(k.apply(json!({"do": "delete_all"}))["ok"], true);
    assert_eq!(k.query(json!({"get": "talk_before"}))["talk"], Value::Null);
    // the answer that comes after its question was deleted is not kept
    assert_eq!(k.apply(json!({"do": "answered", "to": again, "text": "Hallo!", "by": "model"}))["error"], "not_found");
}

#[test]
fn what_cannot_be_kept_says_why() {
    let k = kept(Vec::new());
    for request in [json!({"do": "forget"}), json!({"do": "asked", "text": "Hallo", "speaker": "Alex"}), json!({"get": "page"})] {
        assert_eq!(k.apply(request.clone()), json!({"ok": false, "error": "protocol"}), "{request}");
        assert_eq!(k.query(request), json!({"ok": false, "error": "protocol"}));
    }
    let asked = k.asked("Hallo", "");
    let unknown = k.apply(json!({"do": "answered", "to": asked, "text": "Hallo!", "by": "phone", "action": "phone.dance"}));
    assert_eq!(unknown, json!({"ok": false, "error": "invalid", "rule": "message_action"}));
}
