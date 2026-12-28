//! A conversation without hands across the boundary: what a sentence is that the user says while Iris speaks, what the
//! model is told of a spoken turn, and of an answer that was interrupted. Invented examples.

mod common;

use common::*;
use iris_ffi::{Heard, History, IrisCore};
use serde_json::{json, Value};

fn heard(core: &IrisCore, text: &str, said: &str) -> Heard {
    core.agent_heard(text.into(), "de".into(), said.into())
}

fn instruction(fake: &Fake) -> String {
    fake.0.lock().unwrap().requests.last().unwrap()["messages"][0]["content"].as_str().unwrap().to_string()
}

fn earlier(fake: &Fake) -> Vec<String> {
    let requests = &fake.0.lock().unwrap().requests;
    let messages = requests.last().unwrap()["messages"].as_array().unwrap();
    messages[1..messages.len() - 1].iter().map(|m| m["content"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_reaction_is_none_while_something_is_asked() {
    let ask = calls(&[("calendar_event", json!({"title": "Zahnarzt", "date": "2026-11-20", "time": "16:30"}))]);
    let (core, _fake) = setup_with(vec![(200, ask), (200, text("Sonnig."))], true);
    assert_eq!(heard(&core, "Mhm.", ""), Heard::Reaction);
    assert_eq!(heard(&core, "Okay.", "Am Freitag hast du Sport."), Heard::Reaction);
    assert_eq!(heard(&core, "Okay.", "Soll ich das eintragen?"), Heard::Sentence);
    assert_eq!(heard(&core, "Stopp!", "Am Freitag hast du Sport."), Heard::Stop);
    assert_eq!(heard(&core, "Nein, später", ""), Heard::Sentence);

    // a confirmation that waits, although the app passes nothing Iris said
    let result = turn(&core, "Trag Freitag halb fünf Zahnarzt ein");
    assert_eq!(result["kind"], "confirm", "{result}");
    assert_eq!(heard(&core, "Ja, okay.", ""), Heard::Sentence);
    assert_eq!(heard(&core, "Stopp", ""), Heard::Stop);
    // after something else it is not what was asked last, and an "mhm" is one again
    assert_eq!(turn(&core, "Wie wird das Wetter?")["kind"], "answer");
    assert_eq!(open(&core)[0]["asked"], false);
    assert_eq!(heard(&core, "Mhm.", "Sonnig."), Heard::Reaction);
    let id = open(&core)[0]["id"].clone();
    core.agent_cancel(id.as_str().unwrap().into());
}

#[test]
fn a_question_of_a_skill_takes_a_yes_too() {
    let (core, _fake) = setup(Vec::new());
    let reply: Value = serde_json::from_str(&core.process("Erinnere mich an den Müll".into(), "de".into())).unwrap();
    assert_eq!(reply["kind"], "question", "{reply}");
    assert_eq!(heard(&core, "Okay", ""), Heard::Sentence);
    core.cancel_question();
    assert_eq!(heard(&core, "Okay", ""), Heard::Reaction);
}

#[test]
fn only_a_spoken_turn_is_told_how_to_speak() {
    let (core, fake) = setup(vec![(200, text("Hallo.")), (200, text("Hallo."))]);
    say_with(&core, "Hallo", &[], json!({}));
    let written = instruction(&fake);
    say_with(&core, "Hallo", &[], json!({"spoken": true}));
    let spoken = instruction(&fake);
    let added = spoken.strip_prefix(&written).expect("it only adds to the instruction");
    assert!(added.contains("vorgelesen") && added.contains("Gerede"), "{added}");
}

#[test]
fn an_interrupted_answer_is_read_as_far_as_it_was_heard() {
    let (core, fake) = setup(vec![(200, text("Gut.")), (200, text("Gut.")), (200, text("Gut."))]);
    let history = History::in_memory().unwrap();
    core.set_history(history.clone());
    let apply = |request: Value| -> Value { serde_json::from_str(&history.apply(request.to_string())).unwrap() };
    let asked = |words: &str| apply(json!({"do": "asked", "text": words, "provider": {"kind": "open_router"}}))["place"].as_i64().unwrap();

    let first = asked("Was steht an?");
    let answer = apply(json!({"do": "answered", "to": first, "text": "Montag Sport. Dienstag Zahnarzt.", "by": "model"}))["place"].as_i64().unwrap();
    assert_eq!(apply(json!({"do": "interrupted", "place": answer, "heard": "Montag Sport."}))["ok"], true);
    let next = asked("Nein, später");
    say_with(&core, "Nein, später", &[], json!({"said": next}));
    let told = earlier(&fake);
    assert!(told[1].starts_with("Montag Sport. (") && !told[1].contains("Zahnarzt"), "{}", told[1]);

    // the chat keeps all of it, and hearing it to the end takes the mark away
    let page: Value = serde_json::from_str(&history.query(json!({"get": "talk_before", "place": null}).to_string())).unwrap();
    let page: Value = serde_json::from_str(&history.query(json!({"get": "page", "talk": page["talk"]["id"], "before": null, "count": 5}).to_string())).unwrap();
    assert_eq!(page["messages"][1]["text"], "Montag Sport. Dienstag Zahnarzt.", "{page}");
    apply(json!({"do": "interrupted", "place": answer, "heard": "Montag Sport. Dienstag Zahnarzt."}));
    say_with(&core, "Nein, später", &[], json!({"said": next}));
    assert_eq!(earlier(&fake)[1], "Montag Sport. Dienstag Zahnarzt.");

    // only an answer can be interrupted
    for place in [first, 99] {
        assert_eq!(apply(json!({"do": "interrupted", "place": place, "heard": ""})), json!({"ok": false, "error": "not_found"}), "{place}");
    }

    // without a kept conversation the app says it with the answer
    let kept = [json!({"role": "user", "content": "Was steht an?"}), json!({"role": "assistant", "content": "Montag Sport. Dienstag Zahnarzt.", "heard": ""})];
    say(&core, "Nein, später", &kept);
    assert!(earlier(&fake)[1].starts_with('('), "{:?}", earlier(&fake));
}
