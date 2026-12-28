//! What a turn says about its requests: the numbers of the provider added up over the rounds, and an estimate per part.

use super::*;

/// `reply` with the tokens it took.
fn took(mut reply: Value, input: u64, output: u64, more: Value) -> Value {
    reply["usage"] = json!({"prompt_tokens": input, "completion_tokens": output, "total_tokens": input + output});
    for (name, value) in more.as_object().unwrap() {
        reply["usage"][name] = value.clone();
    }
    reply
}

fn time() -> Value {
    calls(&[("clock_time", json!({}))])
}

fn cached(tokens: u64) -> Value {
    json!({"cached_tokens": tokens})
}

fn spent(replies: Vec<Value>) -> Spent {
    let mut agent = new_agent(Script::new(replies));
    let (m, actions) = (model(), every());
    agent.start(request("Wie spät ist es?", &m, &actions), &Phone::default());
    *agent.spent()
}

#[test]
fn the_rounds_of_a_turn_are_added_up() {
    let s = spent(vec![
        took(time(), 1_000, 20, json!({"prompt_tokens_details": cached(0), "cost": 0.0005})),
        took(text("Zwei Uhr."), 1_100, 8, json!({"prompt_tokens_details": cached(1_000), "cost": 0.00025})),
    ]);
    assert_eq!((s.rounds, s.unknown_rounds, s.input, s.output, s.cached, s.cost_usd), (2, 0, Some(2_100), Some(28), Some(1_000), Some(0.00075)));
}

#[test]
fn a_number_nobody_named_is_missing_and_a_sum_never_too_low() {
    let s = spent(vec![time(), text("Zwei Uhr.")]);
    assert_eq!((s.rounds, s.unknown_rounds), (2, 2));
    let named = json!(s);
    assert!(["input", "output", "cached", "cost_usd"].iter().all(|f| named.get(f).is_none()), "{named}");

    // the price and the cache of one round are unknown, whichever it is
    let priced = || took(time(), 10, 1, json!({"prompt_tokens_details": cached(5), "cost": 0.5}));
    let bare = || took(time(), 10, 1, json!({"prompt_tokens_details": null}));
    for replies in [vec![priced(), bare(), priced(), text("Ja.")], vec![bare(), priced(), priced(), text("Ja.")]] {
        let s = spent(replies);
        assert_eq!((s.rounds, s.unknown_rounds, s.input, s.output, s.cached, s.cost_usd), (4, 1, Some(30), Some(3), None, None));
    }
}

#[test]
fn a_failure_says_what_came_before_it() {
    let script = Script::new(vec![took(time(), 1_000, 20, json!({}))]);
    script.replies.lock().unwrap().push_back((503, Value::Null));
    let mut agent = new_agent(script);
    let (m, actions) = (model(), every());
    let outcome = agent.start(request("Wie spät ist es?", &m, &actions), &Phone::default());
    assert!(matches!(&outcome, Outcome::Failed { error, .. } if error == "model"), "{outcome:?}");
    let s = agent.spent();
    assert_eq!((s.rounds, s.unknown_rounds, s.input, s.output), (2, 1, Some(1_000), Some(20)));

    // the model never answers in text
    let s = spent(vec![took(time(), 10, 1, json!({})); MAX_ROUNDS]);
    assert_eq!((s.rounds, s.unknown_rounds, s.input), (MAX_ROUNDS, 0, Some(10 * MAX_ROUNDS as u64)));
}

#[test]
fn what_came_before_a_question_is_not_counted_again_after_it() {
    let remove = calls(&[("note_remove", json!({"text": "Milch"}))]);
    for yes in [true, false] {
        let mut agent = new_agent(Script::new(vec![took(remove.clone(), 1_000, 20, json!({})), took(text("Gut."), 1_200, 4, json!({})), took(text("Hallo."), 900, 3, json!({}))]));
        let (m, actions) = (model(), every());
        assert!(matches!(agent.start(request("Lösch die Notiz mit Milch", &m, &actions), &Phone::default()), Outcome::Confirm { .. }));
        assert_eq!((agent.spent().rounds, agent.spent().input), (1, Some(1_000)));
        assert!(matches!(answer(&mut agent, yes, &Phone::default()), Outcome::Answer { .. }));
        assert_eq!((agent.spent().rounds, agent.spent().input, agent.spent().output), (1, Some(1_200), Some(4)));
        agent.start(request("Hallo", &m, &actions), &Phone::default());
        assert_eq!((agent.spent().rounds, agent.spent().input), (1, Some(900)), "a new turn begins at nothing");
    }
}

#[test]
fn the_parts_say_where_the_tokens_go() {
    let run = |replies: Vec<Value>, memory: &str, history: &[Earlier]| {
        let script = Script::new(replies);
        let mut agent = new_agent(script.clone());
        let (m, actions) = (model(), every());
        agent.start(Request { memory, history, ..request("Wie spät ist es?", &m, &actions) }, &Phone::default());
        (agent.spent().parts, script.sent())
    };
    let history: Vec<Earlier> = ["user", "assistant"].map(|role| serde_json::from_value(json!({"role": role, "content": "a".repeat(300)})).unwrap()).to_vec();
    let (bare, _) = run(vec![text("Ja.")], "", &[]);
    assert_eq!((bare.memory, bare.history, bare.results), (0, 0, 0));
    assert!(bare.character > 100 && bare.tools > 500 && bare.other > 100, "{bare:?}");

    let (one, _) = run(vec![text("Ja.")], &"b".repeat(600), &history);
    assert_eq!((one.memory, one.history, one.character, one.tools), (200, 200, bare.character, bare.tools));
    // what every part is measured with rounds up, so the whole is close to the sum of the parts
    let (two, sent) = run(vec![time(), text("Ja.")], &"b".repeat(600), &history);
    assert_eq!((two.memory, two.history, two.character), (400, 400, 2 * one.character), "sent twice, counted twice");
    assert!(two.results > 0 && two.results < 30, "{two:?}");
    let sum = two.character + two.guidance + two.memory + two.history + two.tools + two.results + two.other;
    let real: usize = sent.iter().map(|r| {
        let texts: usize = r["messages"].as_array().unwrap().iter().filter_map(|m| m["content"].as_str()).map(str::len).sum();
        texts + r["tools"].as_array().unwrap().iter().map(|t| t.to_string().len()).sum::<usize>()
    }).sum();
    assert!(sum.abs_diff(real.div_ceil(3)) < 100, "{sum} for {real} bytes");
}

/// The model streams, as it does on the phone.
struct Stream(&'static str);

impl Transport for Stream {
    fn execute(&self, _: HttpRequest) -> iris_cloud::Result<HttpResponse> {
        unreachable!("it streams")
    }
    fn stream(&self, _: HttpRequest, sink: iris_cloud::Chunks) -> iris_cloud::Result<HttpResponse> {
        self.0.as_bytes().chunks(5).all(|piece| sink(piece));
        Ok(HttpResponse { status: 200, headers: Default::default(), body: Vec::new() })
    }
}

#[test]
fn a_stream_names_it_in_its_last_event() {
    let spent = |body: &'static str| {
        let (mut agent, _) = heard_agent(Arc::new(Stream(body)));
        let (m, actions) = (model(), every());
        agent.start(request("Hallo", &m, &actions), &Phone::default());
        let s = *agent.spent();
        (s.rounds, s.unknown_rounds, s.input, s.output, s.cached, s.cost_usd)
    };
    const HELLO: &str = r#"data: {"choices":[{"delta":{"content":"Hallo."},"finish_reason":"stop"}]}"#;
    let with = |last: &str| -> &'static str { Box::leak(format!("{HELLO}\n\n{last}data: [DONE]\n\n").into_boxed_str()) };
    assert_eq!(spent(with("")), (1, 1, None, None, None, None));
    // Venice: the price stands beside `usage`
    let venice = r#"data: {"choices":[],"usage":{"prompt_tokens":812,"completion_tokens":12,"prompt_tokens_details":{"cached_tokens":640}},"cost":{"usd":0.0001,"diem":0}}"#;
    assert_eq!(spent(with(&format!("{venice}\n\n"))), (1, 0, Some(812), Some(12), Some(640), Some(0.0001)));
    // paid in DIEM: no dollars does not mean that it was free
    let diem = venice.replace(r#""usd":0.0001,"diem":0"#, r#""usd":0,"diem":0.0001"#);
    assert_eq!(spent(with(&format!("{diem}\n\n"))).5, None);
    // OpenRouter: in `usage`, and a free model costs nothing
    let free = r#"data: {"choices":[{"delta":{}}],"usage":{"prompt_tokens":812,"completion_tokens":12,"cost":0}}"#;
    assert_eq!(spent(with(&format!("{free}\n\n"))), (1, 0, Some(812), Some(12), None, Some(0.0)));
}
