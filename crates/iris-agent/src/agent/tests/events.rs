//! What the user hears of a turn while it runs: sentences before the answer, the steps, and in which order.

use super::rounds::Steps;
use super::*;
use crate::provider::FunctionCall;

/// The events in short: `say 1 open Ich sehe`, `start school.homework Hausaufgaben`, `end school.homework ok`.
fn story(heard: &Heard) -> Vec<String> {
    let heard = heard.lock().unwrap();
    assert!(heard.iter().enumerate().all(|(i, e)| e.seq as usize == i + 1 && e.turn == heard[0].turn), "{heard:?}");
    let line = |e: &Event| match json!(e) {
        v if v["kind"] == "say" => format!("say {} {} {}", v["id"], v["state"].as_str().unwrap(), v["text"].as_str().unwrap()),
        v if v["state"] == "started" => format!("start {} {}", v["action"].as_str().unwrap(), v["word"].as_str().unwrap_or("-")),
        v => format!("end {} {}", v["action"].as_str().unwrap(), v["error"].as_str().unwrap_or(if v["ok"] == true { "ok" } else { "?" })),
    };
    heard.iter().map(line).collect()
}

/// A reply that says `text` beside its `calls`.
fn beside(text: &str, made: &[(&str, Value)]) -> Value {
    let mut reply = calls(made);
    reply["choices"][0]["message"]["content"] = json!(text);
    reply
}

fn say(text: &str) -> (&'static str, Value) {
    ("say", json!({"text": text}))
}

fn homework() -> (&'static str, Value) {
    ("school_homework", json!({}))
}

fn turn(replies: Vec<Value>) -> (Vec<String>, Outcome, Vec<Value>) {
    let script = Script::new(replies);
    let (mut agent, heard) = heard_agent(script.clone());
    let (m, actions) = (model(), every());
    let outcome = agent.start(request("Was ist morgen?", &m, &actions), &Steps::default());
    (story(&heard), outcome, script.sent())
}

/// The result of the call `id` in a request.
fn result(request: &Value, id: &str) -> Value {
    let messages = request["messages"].as_array().unwrap();
    let message = messages.iter().rfind(|m| m["tool_call_id"] == id).unwrap();
    serde_json::from_str(message["content"].as_str().unwrap()).unwrap()
}

#[test]
fn a_sentence_beside_the_calls_stays_and_the_answer_is_another_one() {
    let (story, outcome, sent) = turn(vec![beside("Ich sehe nach.", &[homework()]), text("Mathe, Seite 12.")]);
    assert_eq!(story, [
        "say 1 open Ich sehe nach.",
        "say 1 interim Ich sehe nach.",
        "start school.homework Hausaufgaben",
        "end school.homework ok",
        "say 3 open Mathe, Seite 12.",
        "say 3 answer Mathe, Seite 12.",
    ]);
    let Outcome::Answer { text, done, .. } = outcome else { panic!("{outcome:?}") };
    assert_eq!((text.as_str(), done.len()), ("Mathe, Seite 12.", 1), "the sentence is neither in the answer nor among the actions");
    assert_eq!(sent[1]["messages"][2]["content"], "Ich sehe nach.", "the model sees within the turn what it said");
}

#[test]
fn a_sentence_said_with_the_tool_comes_where_the_model_put_it() {
    let (story, outcome, sent) = turn(vec![calls(&[homework(), say("Jetzt noch das Wetter."), ("weather_show", json!({}))]), text("Mathe, und es regnet.")]);
    assert_eq!(story[..5], [
        "start school.homework Hausaufgaben",
        "end school.homework ok",
        "say 2 interim Jetzt noch das Wetter.",
        "start weather.show Wetter",
        "end weather.show ok",
    ]);
    assert_eq!(result(&sent[1], "c1"), json!({"ok": true}));
    assert!(matches!(outcome, Outcome::Answer { done, .. } if done.len() == 2));
    assert!(sent.iter().all(|r| names(r).contains(&"say".to_string())), "it is always on offer");
}

#[test]
fn a_fifth_sentence_is_not_shown_whichever_way_the_others_came() {
    let two = |a: &str, b: &str| beside(a, &[say(b), homework()]);
    let (story, _, sent) = turn(vec![two("Eins.", "Zwei."), two("Drei.", "Vier."), calls(&[say("Fünf."), homework()]), beside("Sechs.", &[homework()]), text("Fertig.")]);
    assert!(!story.iter().any(|e| e.contains("Fünf")), "{story:?}");
    assert_eq!(result(&sent[3], "c0"), json!({"ok": false, "error": "too_many"}));
    assert!(story.iter().any(|e| e.contains("interim Sechs.")), "text beside the calls was shown while it was written, and what was shown stays");
}

#[test]
fn a_sentence_already_said_is_not_said_again() {
    let (story, _, sent) = turn(vec![beside("Ich sehe nach.", &[say("Ich sehe nach."), homework()]), calls(&[say("Ich sehe nach."), homework()]), text("Mathe.")]);
    assert_eq!(story.iter().filter(|e| e.contains("interim")).count(), 1, "{story:?}");
    assert_eq!(result(&sent[2], "c0"), json!({"ok": true}), "the model has nothing to repair");
}

#[test]
fn a_thought_in_a_sentence_is_not_said() {
    let (story, _, sent) = turn(vec![calls(&[say("<think>geheim</think>Ich sehe nach."), say("<think>geheim ohne Ende"), homework()]), text("Mathe.")]);
    assert_eq!(story[0], "say 1 interim Ich sehe nach.");
    assert!(!story.iter().any(|e| e.contains("geheim")), "{story:?}");
    assert_eq!(result(&sent[1], "c1")["error"], "missing_field");
}

#[test]
fn a_sentence_takes_nothing_from_the_calls_a_reply_may_make() {
    let mut made = vec![say("Ich stelle acht Timer.")];
    made.extend((1..=8).map(|i| ("timer_set", json!({"seconds": i * 60}))));
    let (_, outcome, _) = turn(vec![calls(&made), text("Alle acht laufen.")]);
    assert!(matches!(outcome, Outcome::Answer { done, .. } if done.len() == 8));
}

#[test]
fn what_is_not_carried_out_is_no_step() {
    let replies = vec![calls(&[("load_module", json!({"modules": ["weather"]})), ("weather_show", json!({"when": 3})), ("no_such_tool", json!({})), say("")]), text("Das ging nicht.")];
    let (story, _, sent) = turn(replies);
    assert_eq!(story, ["say 1 open Das ging nicht.", "say 1 answer Das ging nicht."]);
    assert_eq!(result(&sent[1], "c3")["error"], "missing_field");
}

#[test]
fn a_failure_in_the_middle_of_a_text_leaves_nothing_open() {
    // the connection breaks after two words
    struct Breaks(Arc<Mutex<Option<iris_cloud::Chunks>>>);
    impl Transport for Breaks {
        fn execute(&self, _: HttpRequest) -> iris_cloud::Result<HttpResponse> {
            Err(iris_cloud::Error::Network)
        }
        fn stream(&self, _: HttpRequest, sink: iris_cloud::Chunks) -> iris_cloud::Result<HttpResponse> {
            sink(sse(&[json!({"content": "Morgen hast"})]).trim_end_matches("data: [DONE]\n\n").as_bytes());
            *self.0.lock().unwrap() = Some(sink);
            Err(iris_cloud::Error::Network)
        }
    }
    let late = Arc::default();
    let (mut agent, heard) = heard_agent(Arc::new(Breaks(Arc::clone(&late))));
    let (m, actions) = (model(), every());
    assert!(matches!(agent.start(request("Was ist morgen?", &m, &actions), &Phone::default()), Outcome::Failed { .. }));
    assert_eq!(story(&heard), ["say 1 open Morgen hast", "say 1 dropped Morgen hast"]);
    // a host that still had bytes on their way
    let late = late.lock().unwrap().take().unwrap();
    assert!(!late(sse(&[json!({"content": "Morgen hast du"})]).as_bytes()));
    assert_eq!(heard.lock().unwrap().len(), 2, "nothing begins after the end");
}

#[test]
fn a_confirmed_action_is_a_step_of_the_turn_that_carries_it_out() {
    let script = Script::new(vec![beside("Ich lösche sie.", &[("note_remove", json!({"text": "Milch"}))]), text("Sie ist weg.")]);
    let (mut agent, asked) = heard_agent(script);
    let (m, actions) = (model(), every());
    assert!(matches!(agent.start(request("Lösch die Notiz mit Milch", &m, &actions), &Phone::default()), Outcome::Confirm { .. }));
    assert_eq!(story(&asked), ["say 1 open Ich lösche sie.", "say 1 interim Ich lösche sie."]);
    let ticked = follow(&mut agent, "t2");
    answer(&mut agent, true, &Phone::default());
    assert_eq!(asked.lock().unwrap().len(), 2, "nothing more in the turn that asked");
    assert_eq!(ticked.lock().unwrap()[0].turn, "t2");
    assert_eq!(story(&ticked), ["start note.remove Notizen", "end note.remove ok", "say 2 open Sie ist weg.", "say 2 answer Sie ist weg."]);
}

#[test]
fn a_sentence_behind_a_question_is_no_action_that_was_left_undone() {
    let (mut session, call) = asking_session();
    session.queue = [say("Danach das Wetter."), homework()].iter().map(|(name, args)| ToolCall { id: "x".into(), kind: "function".into(), function: FunctionCall { name: name.to_string(), arguments: args.to_string() } }).collect();
    session.left = 1;
    assert_eq!(super::super::desk::behind(&session), [json!({"tool": "school_homework", "arguments": {}})]);
    drop(call);
}
