//! What is shown while a model writes that does not mark the beginning of its thoughts.

use super::*;

const THOUGHT: &str = "Der Nutzer will wissen, wie das Wetter wird.";

fn own_server(name: &str) -> ModelRef {
    ModelRef { provider: Provider::Custom { base_url: format!("https://{name}.example.org/v1") }, model: "own-model".into(), thinks: false, levels: Vec::new() }
}

/// One turn for each of `turns`, each with a new agent as the host makes them: what was shown while it was written, and the answer.
fn shown(model: &ModelRef, turns: Vec<Vec<String>>) -> Vec<(Vec<String>, Outcome)> {
    turns.into_iter().map(|replies| {
        let transport = Arc::new(Streamed { replies: Mutex::new(replies.into()), sent: Mutex::new(Vec::new()) });
        let (mut agent, heard) = heard_agent(transport);
        let actions = every();
        let outcome = agent.start(request("Wie wird das Wetter?", model, &actions), &Phone::default());
        (written(&heard), outcome)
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
    let turns = shown(&m, vec![turn(), turn()]);
    assert_eq!(turns[0].0, ["Ich sehe nach.", "Morgen wird es sonnig."]);
    // the second time it is known that such an answer begins at once, and the thought before the tool still is not shown
    assert_eq!(turns[1].0[0], "Ich sehe nach.");
    assert!(turns[1].0.len() > 4 && turns[1].0[1..].iter().all(|t| "Morgen wird es sonnig.".starts_with(t.as_str())), "{:?}", turns[1].0);
    assert!(turns.iter().all(|(_, outcome)| answer(outcome) == "Morgen wird es sonnig."));
}

#[test]
fn an_answer_after_a_tool_streams_from_the_second_one_on_even_if_every_turn_has_one() {
    let call = json!({"tool_calls": [{"index": 0, "id": "c0", "function": {"name": "clock_time", "arguments": "{}"}}]});
    let turn = || vec![sse(std::slice::from_ref(&call)), pieces("Morgen wird es sonnig.")];
    let turns = shown(&own_server("always-tools"), vec![turn(), turn(), turn()]);
    assert_eq!(turns[0].0, ["Morgen wird es sonnig."]);
    assert!(turns[1..].iter().all(|(seen, _)| seen.len() > 3), "{turns:?}");
}

/// Neither says that the model does not think, so neither is shown on the way nor makes the next thought appear.
#[test]
fn a_thought_that_breaks_off_or_ends_in_a_tool_call_teaches_nothing() {
    let broken = format!("data: {}\n\n", json!({"choices": [{"delta": {"content": THOUGHT}}]}));
    let calling = sse(&[json!({"content": THOUGHT}), json!({"tool_calls": [{"index": 0, "id": "c0", "function": {"name": "clock_time", "arguments": "{}"}}]})]);
    for (server, first) in [("broken", vec![broken]), ("calling", vec![calling, pieces("Sonnig.")])] {
        let turns = shown(&own_server(server), vec![first, vec![pieces("Noch ein Gedanke.</think>Sonnig.")]]);
        for (seen, _) in turns {
            assert!(seen.iter().all(|t| "Sonnig.".starts_with(t.as_str())), "{server}: {seen:?}");
        }
    }
}

#[test]
fn a_thought_cut_off_is_no_answer_once_the_model_is_known_to_begin_with_one() {
    let cut = format!("data: {}\n\ndata: {}\n\n", json!({"choices": [{"delta": {"content": THOUGHT}}]}), json!({"choices": [{"delta": {}, "finish_reason": "length"}]}));
    let turns = shown(&own_server("known"), vec![vec![pieces("Ein Gedanke.</think>Sonnig.")], vec![cut]]);
    assert!(turns[1].0.is_empty());
    assert!(matches!(&turns[1].1, Outcome::Failed { error, .. } if error == "protocol"), "{:?}", turns[1].1);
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

/// Text beside a tool call stays in the chat and may be spoken, so what could be a thought must not get there.
#[test]
fn what_may_be_a_thought_is_never_a_sentence_before_the_work() {
    let call = json!({"tool_calls": [{"index": 0, "id": "c0", "function": {"name": "clock_time", "arguments": "{}"}}]});
    let plain = json!({"choices": [{"finish_reason": "tool_calls", "message": {"content": THOUGHT, "tool_calls": [{"id": "c0", "type": "function", "function": {"name": "clock_time", "arguments": "{}"}}]}}]}).to_string();
    for (server, first) in [("streams", sse(&[json!({"content": THOUGHT}), call])), ("in-one-piece", plain)] {
        let transport = Arc::new(Streamed { replies: Mutex::new([first, pieces("Sonnig.")].into()), sent: Mutex::new(Vec::new()) });
        let (mut agent, heard) = heard_agent(transport);
        let (m, actions) = (own_server(server), every());
        agent.start(request("Wie wird das Wetter?", &m, &actions), &Phone::default());
        let heard = json!(*heard.lock().unwrap());
        assert!(!heard.to_string().contains(THOUGHT), "{server}: {heard}");
    }
}
