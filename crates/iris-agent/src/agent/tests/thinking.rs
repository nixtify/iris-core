//! What is shown while a model writes that does not mark the beginning of its thoughts.

use super::*;

const THOUGHT: &str = "Der Nutzer will wissen, wie das Wetter wird.";

fn own_server(name: &str) -> ModelRef {
    ModelRef { provider: Provider::Custom { base_url: format!("https://{name}.example.org/v1") }, model: "own-model".into(), private: false }
}

/// One turn for each of `turns`, each with a new agent as the host makes them: what was shown while it was written, and the answer.
fn shown(model: &ModelRef, turns: Vec<Vec<String>>) -> Vec<(Vec<String>, Outcome)> {
    turns.into_iter().map(|replies| {
        let transport = Arc::new(Streamed { replies: Mutex::new(replies.into()), sent: Mutex::new(Vec::new()) });
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        let on_text: crate::stream::TextSink = Arc::new(move |t: &str| s.lock().unwrap().push(t.to_string()));
        let actions = every();
        let outcome = Agent::new(transport).start(Request { on_text: Some(on_text), ..request("Wie wird das Wetter?", model, &actions) }, &Phone::default());
        let seen = seen.lock().unwrap().clone();
        (seen, outcome)
    }).collect()
}

/// A reply in pieces of a few characters.
fn pieces(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    sse(&chars.chunks(4).map(|c| json!({"content": c.iter().collect::<String>()})).collect::<Vec<_>>())
}

fn answer(outcome: &Outcome) -> &str {
    let Outcome::Answer { text, .. } = outcome else { panic!("{outcome:?}") };
    text
}

#[test]
fn a_thought_without_a_beginning_is_never_shown() {
    let m = own_server("prefilled");
    let reply = || vec![pieces(&format!("{THOUGHT}\n</think>\n\nMorgen wird es sonnig."))];
    for (seen, outcome) in shown(&m, vec![reply(), reply(), reply()]) {
        assert_eq!(answer(&outcome), "Morgen wird es sonnig.");
        assert!(seen.len() > 2, "the answer itself is streamed: {seen:?}");
        assert!(seen.iter().all(|t| "Morgen wird es sonnig.".starts_with(t.as_str())), "{seen:?}");
    }
}

#[test]
fn a_thought_before_a_tool_is_not_shown_and_the_answer_after_it_waits() {
    let m = own_server("tools");
    let call = json!({"tool_calls": [{"index": 0, "id": "c0", "function": {"name": "clock_time", "arguments": "{}"}}]});
    let first = sse(&[json!({"content": THOUGHT}), json!({"content": "</think>Ich sehe nach."}), call]);
    // many templates open no thought after the result of a tool
    let turn = || vec![first.clone(), pieces("Morgen wird es sonnig.")];
    for (seen, outcome) in shown(&m, vec![turn(), turn()]) {
        assert_eq!(answer(&outcome), "Morgen wird es sonnig.");
        assert_eq!(seen, ["Ich sehe nach.", "Morgen wird es sonnig."]);
    }
}

#[test]
fn a_model_that_does_not_think_streams_from_its_second_reply_on() {
    let turns = shown(&own_server("plain"), vec![vec![pieces("Morgen wird es sonnig.")], vec![pieces("Morgen wird es sonnig.")]]);
    assert_eq!(turns[0].0, ["Morgen wird es sonnig."], "whole, once it is clear");
    assert!(turns[1].0.len() > 3 && turns[1].0.last().unwrap() == "Morgen wird es sonnig.", "{:?}", turns[1].0);
}

#[test]
fn a_reply_that_says_where_its_thought_is_streams_at_once() {
    let marked = pieces(&format!("<think>{THOUGHT}</think>Morgen wird es sonnig."));
    for (server, field) in [("field-a", "reasoning_content"), ("field-b", "reasoning")] {
        let apart = sse(&[json!({field: THOUGHT}), json!({"content": "Morgen wird "}), json!({"content": "es sonnig."})]);
        assert_eq!(shown(&own_server(server), vec![vec![apart]])[0].0, ["Morgen wird", "Morgen wird es sonnig."]);
    }
    let seen = shown(&own_server("marked"), vec![vec![marked]]).remove(0).0;
    assert!(seen.len() > 2 && seen.iter().all(|t| "Morgen wird es sonnig.".starts_with(t.as_str())), "{seen:?}");
}

#[test]
fn a_reply_cut_off_at_the_limit_teaches_nothing_and_is_not_shown_on_the_way() {
    let m = own_server("limit");
    let cut = format!("data: {}\n\ndata: {}\n\n", json!({"choices": [{"delta": {"content": THOUGHT}}]}), json!({"choices": [{"delta": {}, "finish_reason": "length"}]}));
    let turns = shown(&m, vec![vec![cut], vec![pieces("Noch ein Gedanke.</think>Sonnig.")]]);
    assert!(turns[0].0.is_empty(), "{:?}", turns[0].0);
    assert!(turns[1].0.iter().all(|t| "Sonnig.".starts_with(t.as_str())), "{:?}", turns[1].0);
}
