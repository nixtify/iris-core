//! "Say that again" and "do that again" in the balanced mode: the phone repeats what it said or did last, because the
//! model knows its private answers only as a placeholder. What the model said last, the model repeats. Through
//! `agent_turn` and `process`, as the app calls them, with a fake phone and a fake model. Invented examples.

mod common;

use common::*;
use iris_ffi::IrisCore;
use serde_json::{json, Value};

const TIME: [&str; 2] = ["Wie spät ist es?", "What time is it?"];
const SAY: [&str; 2] = ["Sag das nochmal.", "Say that again."];
const TIMER: [&str; 2] = ["Stell einen Timer auf 5 Minuten", "Set a timer for 5 minutes"];
const DO: [&str; 2] = ["Mach das nochmal", "Do that again"];
const LANGS: [&str; 2] = ["de", "en"];

/// Where the core sends the sentence in the balanced mode, or what the model answered.
fn balanced(core: &IrisCore, words: &str, lang: &str, online: bool) -> Value {
    let model = json!({"provider": {"kind": "open_router"}, "model": "m", "private": false});
    let settings = json!({"mode": "balanced", "tier": "auto", "models": {"blitz": model, "standard": model, "max": model}});
    serde_json::from_str(&core.agent_turn(json!({"text": words, "lang": lang, "online": online, "settings": settings}).to_string())).unwrap()
}

/// The phone answers the sentence itself.
fn phone(core: &IrisCore, words: &str, lang: &str) -> Value {
    serde_json::from_str(&core.process(words.into(), lang.into())).unwrap()
}

/// The core leaves the sentence to the phone as a repetition, and that is what the phone says.
fn repeated(core: &IrisCore, words: &str, lang: &str, online: bool) -> Value {
    let r = balanced(core, words, lang, online);
    assert_eq!((&r["kind"], &r["reason"], &r["offline"]), (&json!("local"), &json!("repeat"), &json!(false)), "{words}: {r}");
    phone(core, words, lang)
}

fn requests(fake: &Fake) -> usize {
    fake.0.lock().unwrap().requests.len()
}

fn timers(fake: &Fake) -> usize {
    fake.0.lock().unwrap().entries.iter().filter(|e| e["kind"] == "TIMER").count()
}

#[test]
fn the_phone_says_its_own_answer_again_and_asks_no_model() {
    for (i, lang) in LANGS.into_iter().enumerate() {
        let (core, fake) = setup(Vec::new());
        let first = phone(&core, TIME[i], lang);
        assert!(first["text"].as_str().unwrap().contains("14"), "{first}");
        // as often as it is asked for, with and without a connection
        for online in [true, false, true] {
            assert_eq!(repeated(&core, SAY[i], lang, online)["text"], first["text"], "{lang}");
        }
        assert_eq!(requests(&fake), 0);
    }
}

#[test]
fn the_phone_does_its_own_request_again() {
    for (i, lang) in LANGS.into_iter().enumerate() {
        let (core, fake) = setup(Vec::new());
        phone(&core, TIMER[i], lang);
        for n in 2..=3 {
            repeated(&core, DO[i], lang, true);
            assert_eq!(timers(&fake), n, "{lang}");
        }
        assert_eq!(requests(&fake), 0);
    }
}

#[test]
fn without_an_answer_of_the_phone_the_model_is_asked() {
    for (i, lang) in LANGS.into_iter().enumerate() {
        for words in [SAY[i], DO[i]] {
            let (core, fake) = setup(vec![(200, text("Was denn?"))]);
            assert_eq!(balanced(&core, words, lang, true)["kind"], "answer", "{words}");
            assert_eq!(requests(&fake), 1);
        }
    }
}

#[test]
fn the_answer_to_a_question_of_the_phone_is_no_request_to_repeat() {
    let (core, fake) = setup(vec![(200, text("Gern."))]);
    assert_eq!(phone(&core, "Setz Milch auf die Liste", "de")["kind"], "question");
    let done = phone(&core, "Einkaufsliste", "de");
    assert_eq!(done["kind"], "done", "{done}");
    // "Einkaufsliste" alone would read the list out; the model knows from the conversation what was asked for
    assert_eq!(balanced(&core, DO[0], "de", true)["reason"], "hard");
    assert_eq!(requests(&fake), 1);
    // a new request in place of the answer can be repeated
    phone(&core, "Setz Brot auf die Liste", "de");
    let time = phone(&core, TIME[0], "de");
    assert_eq!(repeated(&core, DO[0], "de", true)["text"], time["text"]);
}

#[test]
fn what_the_model_said_last_the_model_repeats() {
    for (i, lang) in LANGS.into_iter().enumerate() {
        let (core, fake) = setup(vec![(200, text("Ein Witz.")), (200, text("Ein Witz.")), (200, text("Was genau?"))]);
        phone(&core, TIMER[i], lang);
        // the app does not have to say that the model has answered
        assert_eq!(balanced(&core, "Witz", lang, true)["kind"], "answer");
        for words in [SAY[i], DO[i]] {
            assert_eq!(balanced(&core, words, lang, true)["reason"], "hard", "{words}");
        }
        assert_eq!((requests(&fake), timers(&fake)), (3, 1));
    }
}

#[test]
fn an_action_of_the_model_is_nothing_the_phone_could_repeat() {
    let (core, fake) = setup(vec![(200, calls(&[("timer_set", json!({"seconds": 300}))])), (200, text("Läuft.")), (200, text("Welchen?"))]);
    assert_eq!(balanced(&core, "Eier", "de", true)["kind"], "answer");
    assert_eq!(balanced(&core, DO[0], "de", true)["reason"], "hard");
    assert_eq!((requests(&fake), timers(&fake)), (3, 1));
}

#[test]
fn a_question_of_the_model_is_not_reached_past_either() {
    let (core, _fake) = setup_with(vec![(200, calls(&[("notification_reply", json!({"message": "Ja", "from": "Alex"}))])), (200, text("Gut."))], true);
    phone(&core, TIME[0], "de");
    assert_eq!(balanced(&core, "Antworte Alex mit Ja", "de", true)["kind"], "confirm");
    assert_eq!(phone(&core, SAY[0], "de")["kind"], "unhandled");
}

#[test]
fn a_model_that_fails_has_said_nothing() {
    let (core, fake) = setup(vec![(500, Value::Null)]);
    let first = phone(&core, TIME[0], "de");
    let failed = balanced(&core, "Witz", "de", true);
    assert_eq!((&failed["kind"], &failed["fallback"]), (&json!("failed"), &json!("local")), "{failed}");
    let asked = requests(&fake);
    assert_eq!(repeated(&core, SAY[0], "de", true)["text"], first["text"]);
    assert_eq!(requests(&fake), asked);
}
