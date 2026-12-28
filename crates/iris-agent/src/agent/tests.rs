//! The tool loop against a scripted provider.

use super::*;
use crate::events::{Event, What};
use crate::provider::Provider;
use iris_cloud::{HttpRequest, HttpResponse};
use iris_core::actions::registry;
use std::sync::Mutex;

mod after_results;
mod confirming;
mod days;
mod events;
mod guidance;
mod privacy;
mod room;
mod rounds;
mod thinking;
mod usage;

/// Answers each request with the next of a list of replies and keeps the requests.
struct Script {
    replies: Mutex<VecDeque<(u16, Value)>>,
    sent: Mutex<Vec<Value>>,
}

impl Script {
    fn new(replies: Vec<Value>) -> Arc<Self> {
        Arc::new(Self { replies: Mutex::new(replies.into_iter().map(|r| (200, r)).collect()), sent: Mutex::new(Vec::new()) })
    }
    fn sent(&self) -> Vec<Value> {
        self.sent.lock().unwrap().clone()
    }
}

impl Transport for Script {
    fn execute(&self, request: HttpRequest) -> iris_cloud::Result<HttpResponse> {
        self.sent.lock().unwrap().push(serde_json::from_slice(&request.body).unwrap());
        let (status, body) = self.replies.lock().unwrap().pop_front().expect("a reply for every request");
        Ok(HttpResponse { status, headers: Default::default(), body: body.to_string().into_bytes() })
    }
}

#[derive(Default)]
struct Phone(Mutex<Vec<Checked>>);

impl Executor for Phone {
    fn now_ms(&self) -> i64 {
        NOW
    }
    fn execute(&self, action: &Checked, _: Option<&str>) -> Value {
        self.0.lock().unwrap().push(action.clone());
        json!({"ok": true})
    }
}

impl Phone {
    fn ids(&self) -> Vec<String> {
        self.0.lock().unwrap().iter().map(|c| c.id.clone()).collect()
    }
}

fn calls(calls: &[(&str, Value)]) -> Value {
    let calls: Vec<Value> = calls.iter().enumerate().map(|(i, (name, args))| json!({"id": format!("c{i}"), "type": "function", "function": {"name": name, "arguments": args.to_string()}})).collect();
    json!({"choices": [{"finish_reason": "tool_calls", "message": {"content": null, "tool_calls": calls}}]})
}

fn text(t: &str) -> Value {
    json!({"choices": [{"finish_reason": "stop", "message": {"content": t}}]})
}

fn model() -> ModelRef {
    ModelRef { provider: Provider::OpenRouter, model: "vendor/model".into(), thinks: false, levels: Vec::new() }
}

// 2026-11-18 14:00 in Berlin
pub(super) const NOW: i64 = 1_795_006_800_000;

fn request<'a>(text: &'a str, model: &'a ModelRef, actions: &'a [&'a Action]) -> Request<'a> {
    Request { begun: Desk::default().begin(NOW), lang: "de", zone: "Europe/Berlin", model, options: Options::default(), memory: "", history: &[], text, actions, likely: &[], privacy: None, spoken: false }
}

fn new_agent(transport: Arc<dyn Transport>) -> Agent {
    Agent::new(transport, Arc::default())
}

type Heard = Arc<Mutex<Vec<Event>>>;

/// An agent whose turns are followed, and what was heard of them.
fn heard_agent(transport: Arc<dyn Transport>) -> (Agent, Heard) {
    let mut agent = new_agent(transport);
    let heard = follow(&mut agent, "t1");
    (agent, heard)
}

fn follow(agent: &mut Agent, turn: &str) -> Heard {
    let heard = Heard::default();
    let into = heard.clone();
    agent.report_to(Events::new(turn, "de", Arc::new(move |e: &Event| into.lock().unwrap().push(e.clone()))));
    heard
}

/// What was shown of the texts while they were written, in order.
fn written(heard: &Heard) -> Vec<String> {
    let text = |e: &Event| if let What::Say { text, state: Said::Open, .. } = &e.what { Some(text.clone()) } else { None };
    heard.lock().unwrap().iter().filter_map(text).collect()
}

fn open_questions(agent: &Agent) -> Vec<Question> {
    agent.desk.questions(NOW)
}

fn waits(agent: &Agent) -> bool {
    !open_questions(agent).is_empty()
}

/// Ticks or declines what is open; a failure with the code of the refusal when nothing is.
fn answer(agent: &mut Agent, yes: bool, executor: &dyn Executor) -> Outcome {
    let id = open_questions(agent).pop().map(|q| q.id).unwrap_or_default();
    agent.confirm(&id, yes, executor).unwrap_or_else(|refused| Outcome::Failed { error: refused.to_string(), done: Vec::new() })
}

fn dismiss(agent: &Agent) {
    let id = open_questions(agent).pop().unwrap().id;
    assert!(agent.desk.close(&id).is_ok());
}

/// A turn that waits, and its call without a result.
pub(super) fn asking_session() -> (Session, ToolCall) {
    let (m, actions) = (model(), every());
    let mut agent = new_agent(Script::new(vec![calls(&[("note_delete", json!({"id": "Milch"}))])]));
    assert!(matches!(agent.start(request("Lösch die Notiz mit Milch", &m, &actions), &Phone::default()), Outcome::Confirm { .. }));
    let id = open_questions(&agent).pop().unwrap().id;
    let Closed(open) = agent.desk.close(&id).unwrap();
    let Paused { session, call, .. } = open.paused.unwrap();
    (session, call)
}

fn names(request: &Value) -> Vec<String> {
    request["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap().to_string()).collect()
}

fn run_declining(agent: &mut Agent, request: Request, executor: &dyn Executor) -> Outcome {
    let mut outcome = agent.start(request, executor);
    while matches!(outcome, Outcome::Confirm { .. }) {
        outcome = answer(agent, false, executor);
    }
    outcome
}

fn every() -> Vec<&'static Action> {
    registry().all().iter().collect()
}

#[test]
fn a_shopping_sentence_becomes_list_entries_and_the_model_answers() {
    // "Wir brauchen noch Milch, Eier und Brot" must not turn into a reminder (the bug of the old JSON plan)
    let script = Script::new(vec![calls(&[("list_add", json!({"list": "Einkauf", "items": [{"title": "Milch"}, {"title": "Eier"}, {"title": "Brot"}]}))]), text("Steht auf der Einkaufsliste.")]);
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let outcome = new_agent(script.clone()).start(request("Wir brauchen noch Milch, Eier und Brot", &m, &actions), &phone);
    match outcome {
        Outcome::Answer { text, done, .. } => {
            assert_eq!(text, "Steht auf der Einkaufsliste.");
            assert_eq!(done.len(), 1);
            assert_eq!(done[0].args["items"], json!([{"title": "Milch"}, {"title": "Eier"}, {"title": "Brot"}]));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(phone.ids(), ["list.add"]);
    let sent = script.sent();
    assert_eq!(sent.len(), 2);
    // the second request carries the call and its result
    let messages = sent[1]["messages"].as_array().unwrap();
    assert_eq!(messages[messages.len() - 2]["role"], "assistant");
    assert_eq!(messages[messages.len() - 1], json!({"role": "tool", "tool_call_id": "c0", "content": "{\"ok\":true}"}));
    assert_eq!(sent[0]["messages"][0]["role"], "system");
    assert!(sent[0]["messages"][0]["content"].as_str().unwrap().contains("2026-11-18"));
}

#[test]
fn an_invalid_call_goes_back_to_the_model_and_nothing_happens() {
    let script = Script::new(vec![
        calls(&[("reminder_create", json!({"title": "Zahnarzt", "date": "2026-11-17", "time": "09:00"}))]),
        calls(&[("reminder_create", json!({"title": "Zahnarzt", "date": "2026-11-19", "time": "09:00"}))]),
        text("Ich erinnere dich morgen um neun."),
    ]);
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let outcome = new_agent(script.clone()).start(request("Erinnere mich morgen um 9 an den Zahnarzt", &m, &actions), &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }));
    assert_eq!(phone.ids(), ["reminder.create"]);
    let second = script.sent()[1]["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(second["content"], json!({"ok": false, "error": "past", "at": "date"}).to_string());
}

#[test]
fn the_model_reads_which_entry_of_a_list_did_not_fit() {
    let script = Script::new(vec![
        calls(&[("list_add", json!({"list": "Einkauf", "items": [{"title": "Milch"}, {"title": "Eier"}, {"title": "Brot\nButter"}]})), ("teleport", json!({}))]),
        text("Das hat nicht geklappt."),
    ]);
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let outcome = new_agent(script.clone()).start(request("Milch, Eier, Brot und Butter auf die Liste", &m, &actions), &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }));
    assert!(phone.ids().is_empty());
    let sent = script.sent()[1]["messages"].as_array().unwrap().clone();
    let results: Vec<&str> = sent[sent.len() - 2..].iter().map(|m| m["content"].as_str().unwrap()).collect();
    // a call that is wrong as a whole has no place to name
    assert_eq!(results, [r#"{"ok":false,"error":"text","at":"items[2].title"}"#, r#"{"ok":false,"error":"unknown_action"}"#]);
}

#[test]
fn sending_waits_for_the_user_and_a_no_is_never_carried_out() {
    let reply = calls(&[("notification_reply", json!({"message": "Bin in zehn Minuten da", "from": "Alex"}))]);
    let script = Script::new(vec![reply.clone(), text("Gut, ich schicke nichts."), reply, text("Gesendet.")]);
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let mut agent = new_agent(script.clone());
    let outcome = agent.start(request("Antworte Alex, dass ich in zehn Minuten da bin", &m, &actions), &phone);
    match &outcome {
        Outcome::Confirm { question: Question { action: id, risk, args, .. }, .. } => {
            assert_eq!(id, "notification.reply");
            assert_eq!(*risk, Risk::Send);
            assert_eq!(args["message"], "Bin in zehn Minuten da");
        }
        other => panic!("{other:?}"),
    }
    assert!(waits(&agent) && phone.ids().is_empty());
    assert!(matches!(answer(&mut agent, false, &phone), Outcome::Answer { .. }));
    assert!(phone.ids().is_empty());
    let declined = script.sent()[1]["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(declined["content"], json!({"ok": false, "error": "declined"}).to_string());
    // asked again, this time confirmed
    assert!(matches!(agent.start(request("Antworte Alex, dass ich in zehn Minuten da bin", &m, &actions), &phone), Outcome::Confirm { .. }));
    assert!(matches!(answer(&mut agent, true, &phone), Outcome::Answer { .. }));
    assert_eq!(phone.ids(), ["notification.reply"]);
}

#[test]
fn a_tool_that_is_not_on_offer_is_refused() {
    let script = Script::new(vec![calls(&[("timer_set", json!({"seconds": 60}))]), text("Das kann ich gerade nicht.")]);
    let phone = Phone::default();
    let m = model();
    let only_notes = [registry().get("note.create").unwrap()];
    let likely = ["note".to_string()];
    let outcome = new_agent(script.clone()).start(Request { likely: &likely, ..request("Timer eine Minute", &m, &only_notes) }, &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }));
    assert!(phone.ids().is_empty());
    assert_eq!(names(&script.sent()[0]), ["note_create", "say"]);
    let refused = script.sent()[1]["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(refused["content"], json!({"ok": false, "error": "unsupported"}).to_string());
}

#[test]
fn a_request_sends_the_likely_and_base_tools_and_the_model_loads_more_in_one_step() {
    // "Stell einen Timer und sag mir, ob es morgen regnet": the network only saw the timer
    let script = Script::new(vec![
        calls(&[("load_module", json!({"modules": ["weather"]}))]),
        calls(&[("timer_set", json!({"seconds": 600})), ("weather_forecast", json!({"days": 2}))]),
        text("Timer läuft, morgen bleibt es trocken."),
    ]);
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let likely = ["timer".to_string()];
    let outcome = new_agent(script.clone()).start(Request { likely: &likely, ..request("Stell einen Timer auf zehn Minuten und sag mir, ob es morgen regnet", &m, &actions) }, &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }), "{outcome:?}");
    assert_eq!(phone.ids(), ["timer.set", "weather.forecast"]);
    let sent = script.sent();
    let first = names(&sent[0]);
    assert!(first.contains(&"timer_set".to_string()) && first.contains(&"memory_remember".to_string()) && first.contains(&"entry_undo".to_string()));
    assert!(!first.contains(&"weather_forecast".to_string()) && first.contains(&"load_module".to_string()));
    assert!(first.len() < actions.len() / 4, "{} of {} tools sent", first.len(), actions.len());
    let loaded = sent[1]["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(loaded["content"], json!({"ok": true, "tools": ["weather_show", "weather_forecast", "weather_hourly"]}).to_string());
    let second = names(&sent[1]);
    assert!(second.contains(&"weather_forecast".to_string()));
    let load = sent[1]["tools"].as_array().unwrap().iter().find(|t| t["function"]["name"] == "load_module").unwrap().clone();
    assert!(!load["function"]["description"].as_str().unwrap().contains("weather ("));
}

#[test]
fn loading_an_unknown_module_is_refused_and_an_available_tool_works_without_loading() {
    let script = Script::new(vec![
        calls(&[("load_module", json!({"modules": ["teleport"]})), ("list_add", json!({"list": "Einkauf", "items": [{"title": "Milch"}]}))]),
        text("Milch steht drauf."),
    ]);
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let likely = ["timer".to_string()];
    let outcome = new_agent(script.clone()).start(Request { likely: &likely, ..request("Milch auf die Liste", &m, &actions) }, &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }));
    assert_eq!(phone.ids(), ["list.add"]);
    let messages = script.sent()[1]["messages"].as_array().unwrap().clone();
    assert_eq!(messages[messages.len() - 2]["content"], json!({"ok": false, "error": "not_found"}).to_string());
}

#[test]
fn a_model_that_never_stops_calling_tools_ends_the_turn() {
    let replies = (0..MAX_ROUNDS).map(|_| calls(&[("clock_time", json!({}))])).collect();
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let outcome = new_agent(Script::new(replies)).start(request("Wie spät ist es", &m, &actions), &phone);
    match outcome {
        Outcome::Failed { error, done } => {
            assert_eq!(error, "steps");
            assert_eq!(done.len(), MAX_ROUNDS);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_provider_error_ends_the_turn_with_its_code() {
    let script = Arc::new(Script { replies: Mutex::new(VecDeque::from([(402, json!({"error": {"code": 402}}))])), sent: Mutex::new(Vec::new()) });
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let outcome = new_agent(script).start(request("Hallo", &m, &actions), &phone);
    assert_eq!(outcome, Outcome::Failed { error: "credits".into(), done: vec![] });
}

#[test]
fn several_calls_in_one_reply_are_carried_out_in_order() {
    let script = Script::new(vec![
        calls(&[("timer_set", json!({"seconds": 600, "label": "Nudeln"})), ("flashlight_set", json!({"on": true}))]),
        text("Timer läuft, Licht ist an."),
    ]);
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let outcome = new_agent(script).start(request("Zehn Minuten Timer für Nudeln und mach das Licht an", &m, &actions), &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }));
    assert_eq!(phone.ids(), ["timer.set", "flashlight.set"]);
}

#[test]
fn the_history_is_bounded_and_carries_only_texts() {
    let script = Script::new(vec![text("Ja.")]);
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let earlier = |message| Earlier { message, informed: Some(false), heard: None, note: false };
    let mut history: Vec<Earlier> = (0..20).map(|i| earlier(Message::User { content: format!("u{i}") })).collect();
    history.push(earlier(Message::Tool { tool_call_id: "x".into(), content: "{}".into() }));
    let mut r = request("Und jetzt?", &m, &actions);
    r.history = &history;
    let _ = run_declining(&mut new_agent(script.clone()), r, &phone);
    let messages = script.sent()[0]["messages"].as_array().unwrap().clone();
    assert_eq!(messages.len(), 1 + crate::MAX_HISTORY + 1);
    assert!(messages.iter().all(|m| m["role"] != "tool"));
    assert_eq!(messages[1]["content"], "u8");
}

/// Streams each reply as server-sent events, cut into pieces of three bytes.
struct Streamed {
    replies: Mutex<VecDeque<String>>,
    sent: Mutex<Vec<Value>>,
}

impl Transport for Streamed {
    fn execute(&self, _: HttpRequest) -> iris_cloud::Result<HttpResponse> {
        panic!("a streamed turn asks with stream()")
    }

    fn stream(&self, request: HttpRequest, on_chunk: iris_cloud::Chunks) -> iris_cloud::Result<HttpResponse> {
        self.sent.lock().unwrap().push(serde_json::from_slice(&request.body).unwrap());
        assert_eq!(request.headers["Accept"], "text/event-stream");
        let body = self.replies.lock().unwrap().pop_front().expect("a reply for every request");
        for piece in body.as_bytes().chunks(3) {
            assert!(on_chunk(piece));
        }
        Ok(HttpResponse { status: 200, headers: Default::default(), body: Vec::new() })
    }
}

fn sse(deltas: &[Value]) -> String {
    let mut out: String = deltas.iter().map(|d| format!("data: {}\n\n", json!({"choices": [{"index": 0, "delta": d}]}))).collect();
    out.push_str("data: [DONE]\n\n");
    out
}

#[test]
fn a_streamed_turn_shows_the_answer_while_it_is_written() {
    let replies = VecDeque::from([
        sse(&[json!({"tool_calls": [{"index": 0, "id": "c0", "function": {"name": "timer_set", "arguments": "{\"seconds\":"}}]}), json!({"tool_calls": [{"index": 0, "function": {"arguments": " 600}"}}]})]),
        sse(&[json!({"content": "Der Timer "}), json!({"content": "läuft zehn Minuten."})]),
    ]);
    let transport = Arc::new(Streamed { replies: Mutex::new(replies), sent: Mutex::new(Vec::new()) });
    let (mut agent, heard) = heard_agent(transport.clone());
    let phone = Phone::default();
    let (m, actions) = (model(), every());
    let outcome = agent.start(request("Stell einen Timer auf zehn Minuten", &m, &actions), &phone);
    match outcome {
        Outcome::Answer { text, .. } => assert_eq!(text, "Der Timer läuft zehn Minuten."),
        other => panic!("{other:?}"),
    }
    assert_eq!(phone.ids(), ["timer.set"]);
    assert_eq!(written(&heard), ["Der Timer", "Der Timer läuft zehn Minuten."]);
    assert!(transport.sent.lock().unwrap().iter().all(|r| r["stream"] == true));
}
