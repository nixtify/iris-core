//! The tool loop: model, checked tool calls, confirmation, results, until the model answers in text.

use crate::prompt;
use crate::provider::{self, Message, Options, ToolCall};
use crate::tier::ModelRef;
use crate::Error;
use iris_cloud::Transport;
use iris_core::actions::{registry, Action, Checked};
use iris_core::tool::{self, Risk, Tool};
use jiff::Zoned;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::sync::Arc;

/// Most model calls in one turn. A model that keeps calling tools without answering ends the turn.
pub const MAX_ROUNDS: usize = 6;
/// Most earlier messages of the conversation that are sent along.
pub const MAX_HISTORY: usize = 12;

/// Carries out a checked action and tells the model what came of it.
pub trait Executor {
    /// `{"ok": true, ...}` with what the model needs to know (a reply text, data that was read), or
    /// `{"ok": false, "error": "<code>"}`.
    fn execute(&self, action: &Checked) -> Value;

    /// Whether this call must wait for the user's yes although its tool does not always (a favorite the user marked
    /// "ask first"). The tool's own confirmation is decided by its risk; this can only add one, never remove it.
    fn asks_first(&self, _action: &Checked) -> bool {
        false
    }
}

/// One request of the user.
pub struct Request<'a> {
    pub lang: &'a str,
    pub now_ms: i64,
    /// IANA name of the time zone.
    pub zone: &'a str,
    pub model: &'a ModelRef,
    pub options: Options,
    /// What the user let Iris keep about them.
    pub memory: &'a str,
    /// Earlier user and assistant texts of this conversation, oldest first.
    pub history: &'a [Message],
    pub text: &'a str,
    /// The actions on offer: the ones the host can carry out now.
    pub actions: &'a [&'a Action],
}

/// An action that was carried out in this turn.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Done {
    pub id: String,
    pub args: Map<String, Value>,
    pub result: Value,
}

/// How a turn ended, or where it waits.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    /// The model answered in text. `done`: the actions carried out on the way.
    Answer { text: String, done: Vec<Done>, truncated: bool },
    /// The model wants an action the user must confirm first ([`Agent::confirm`]).
    Confirm { id: String, args: Map<String, Value>, risk: Risk, done: Vec<Done> },
    /// The turn ended without an answer. `error` is a stable code ([`Error`]).
    Failed { error: String, done: Vec<Done> },
}

struct Session {
    model: ModelRef,
    options: Options,
    tools: Vec<Tool>,
    allowed: Vec<String>,
    now: Zoned,
    messages: Vec<Message>,
    /// Calls of the model's last reply that are not answered yet.
    queue: VecDeque<ToolCall>,
    /// The call that waits for the user's confirmation, with its checked values.
    waiting: Option<(ToolCall, Checked)>,
    rounds: usize,
    done: Vec<Done>,
}

/// The agent of one conversation: at most one turn at a time, which may wait for a confirmation.
pub struct Agent {
    transport: Arc<dyn Transport>,
    session: Option<Session>,
}

impl Agent {
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self { transport, session: None }
    }

    /// Starts a turn. A turn that still waited for a confirmation is dropped: its action is not carried out.
    pub fn start(&mut self, request: Request, executor: &dyn Executor) -> Outcome {
        self.session = None;
        let Some(now) = prompt::clock(request.now_ms, request.zone) else {
            return failed(Error::Protocol, Vec::new());
        };
        let tools = tool::tools(request.actions, request.lang);
        let allowed = tools.iter().map(|t| t.id.clone()).collect();
        let mut messages = vec![Message::System { content: prompt::system(request.lang, &now, request.memory) }];
        let earlier = request.history.iter().filter(|m| match m {
            Message::User { .. } => true,
            Message::Assistant { tool_calls, .. } => tool_calls.is_empty(),
            _ => false,
        });
        let earlier: Vec<&Message> = earlier.collect();
        messages.extend(earlier[earlier.len().saturating_sub(MAX_HISTORY)..].iter().map(|m| (*m).clone()));
        messages.push(Message::User { content: request.text.to_string() });
        self.session = Some(Session {
            model: request.model.clone(),
            options: request.options,
            tools,
            allowed,
            now,
            messages,
            queue: VecDeque::new(),
            waiting: None,
            rounds: 0,
            done: Vec::new(),
        });
        self.drive(executor)
    }

    /// Whether a turn waits for the user to confirm an action.
    pub fn waiting(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.waiting.is_some())
    }

    /// The user's answer to [`Outcome::Confirm`]: carries the action out or tells the model it was declined, and goes
    /// on with the turn. Without a waiting turn: [`Error::Protocol`].
    pub fn confirm(&mut self, yes: bool, executor: &dyn Executor) -> Outcome {
        let Some(session) = self.session.as_mut() else { return failed(Error::Protocol, Vec::new()) };
        let Some((call, checked)) = session.waiting.take() else { return failed(Error::Protocol, Vec::new()) };
        if yes {
            run(session, &call, checked, executor);
        } else {
            session.messages.push(tool_result(&call, &json!({"ok": false, "error": "declined"})));
        }
        self.drive(executor)
    }

    /// Ends the turn; a waiting action is not carried out.
    pub fn cancel(&mut self) {
        self.session = None;
    }

    fn drive(&mut self, executor: &dyn Executor) -> Outcome {
        let Some(s) = self.session.as_mut() else { return failed(Error::Protocol, Vec::new()) };
        loop {
            while let Some(call) = s.queue.pop_front() {
                match registry().check_call(&call.function.name, &call.function.arguments, &s.allowed, &s.now) {
                    Err(reject) => s.messages.push(tool_result(&call, &json!({"ok": false, "error": reject.code()}))),
                    Ok(checked) => {
                        let confirm = s.tools.iter().find(|t| t.id == checked.id).is_some_and(|t| t.confirm) || executor.asks_first(&checked);
                        if confirm {
                            let risk = s.tools.iter().find(|t| t.id == checked.id).map_or(Risk::Act, |t| t.risk);
                            let outcome = Outcome::Confirm { id: checked.id.clone(), args: checked.args.clone(), risk, done: s.done.clone() };
                            s.waiting = Some((call, checked));
                            return outcome;
                        }
                        run(s, &call, checked, executor);
                    }
                }
            }
            if s.rounds >= MAX_ROUNDS {
                let done = std::mem::take(&mut s.done);
                self.session = None;
                return failed(Error::Steps, done);
            }
            s.rounds += 1;
            let reply = match provider::complete(self.transport.as_ref(), &s.model.provider, &s.model.model, &s.messages, &s.tools, &s.options) {
                Ok(r) => r,
                Err(e) => {
                    let done = std::mem::take(&mut s.done);
                    self.session = None;
                    return failed(e, done);
                }
            };
            s.messages.push(Message::Assistant { content: reply.text.clone(), tool_calls: reply.tool_calls.clone() });
            if reply.tool_calls.is_empty() {
                let done = std::mem::take(&mut s.done);
                self.session = None;
                return match reply.text {
                    Some(text) => Outcome::Answer { text, done, truncated: reply.truncated },
                    None => failed(Error::Protocol, done),
                };
            }
            s.queue = reply.tool_calls.into();
        }
    }
}

fn run(s: &mut Session, call: &ToolCall, checked: Checked, executor: &dyn Executor) {
    let result = executor.execute(&checked);
    s.messages.push(tool_result(call, &result));
    s.done.push(Done { id: checked.id, args: checked.args, result });
}

fn tool_result(call: &ToolCall, result: &Value) -> Message {
    Message::Tool { tool_call_id: call.id.clone(), content: result.to_string() }
}

fn failed(error: Error, done: Vec<Done>) -> Outcome {
    Outcome::Failed { error: error.to_string(), done }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Provider;
    use iris_cloud::{HttpRequest, HttpResponse};
    use std::sync::Mutex;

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
        fn execute(&self, action: &Checked) -> Value {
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
        ModelRef { provider: Provider::OpenRouter, model: "vendor/model".into(), private: false }
    }

    // 2026-11-18 14:00 in Berlin
    const NOW: i64 = 1_795_006_800_000;

    fn request<'a>(text: &'a str, model: &'a ModelRef, actions: &'a [&'a Action]) -> Request<'a> {
        Request { lang: "de", now_ms: NOW, zone: "Europe/Berlin", model, options: Options::default(), memory: "", history: &[], text, actions }
    }

    fn run_declining(agent: &mut Agent, request: Request, executor: &dyn Executor) -> Outcome {
        let mut outcome = agent.start(request, executor);
        while matches!(outcome, Outcome::Confirm { .. }) {
            outcome = agent.confirm(false, executor);
        }
        outcome
    }

    fn every() -> Vec<&'static Action> {
        registry().all().iter().collect()
    }

    #[test]
    fn a_shopping_sentence_becomes_list_entries_and_the_model_answers() {
        // "Wir brauchen noch Milch, Eier und Brot" must not turn into a reminder (the bug of the old JSON plan)
        let script = Script::new(vec![calls(&[("list_add", json!({"list": "Einkauf", "items": ["Milch", "Eier", "Brot"]}))]), text("Steht auf der Einkaufsliste.")]);
        let phone = Phone::default();
        let (m, actions) = (model(), every());
        let outcome = Agent::new(script.clone()).start(request("Wir brauchen noch Milch, Eier und Brot", &m, &actions), &phone);
        match outcome {
            Outcome::Answer { text, done, .. } => {
                assert_eq!(text, "Steht auf der Einkaufsliste.");
                assert_eq!(done.len(), 1);
                assert_eq!(done[0].args["items"], json!(["Milch", "Eier", "Brot"]));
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
        let outcome = Agent::new(script.clone()).start(request("Erinnere mich morgen um 9 an den Zahnarzt", &m, &actions), &phone);
        assert!(matches!(outcome, Outcome::Answer { .. }));
        assert_eq!(phone.ids(), ["reminder.create"]);
        let second = script.sent()[1]["messages"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(second["content"], json!({"ok": false, "error": "past"}).to_string());
    }

    #[test]
    fn sending_waits_for_the_user_and_a_no_is_never_carried_out() {
        let reply = calls(&[("notification_reply", json!({"message": "Bin in zehn Minuten da", "from": "Alex"}))]);
        let script = Script::new(vec![reply.clone(), text("Gut, ich schicke nichts."), reply, text("Gesendet.")]);
        let phone = Phone::default();
        let (m, actions) = (model(), every());
        let mut agent = Agent::new(script.clone());
        let outcome = agent.start(request("Antworte Alex, dass ich in zehn Minuten da bin", &m, &actions), &phone);
        match &outcome {
            Outcome::Confirm { id, risk, args, .. } => {
                assert_eq!(id, "notification.reply");
                assert_eq!(*risk, Risk::Send);
                assert_eq!(args["message"], "Bin in zehn Minuten da");
            }
            other => panic!("{other:?}"),
        }
        assert!(agent.waiting() && phone.ids().is_empty());
        assert!(matches!(agent.confirm(false, &phone), Outcome::Answer { .. }));
        assert!(phone.ids().is_empty());
        let declined = script.sent()[1]["messages"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(declined["content"], json!({"ok": false, "error": "declined"}).to_string());
        // asked again, this time confirmed
        assert!(matches!(agent.start(request("Antworte Alex, dass ich in zehn Minuten da bin", &m, &actions), &phone), Outcome::Confirm { .. }));
        assert!(matches!(agent.confirm(true, &phone), Outcome::Answer { .. }));
        assert_eq!(phone.ids(), ["notification.reply"]);
    }

    #[test]
    fn a_new_turn_drops_a_waiting_confirmation() {
        let script = Script::new(vec![calls(&[("note_remove", json!({"text": "Milch"}))]), text("Wie spät?")]);
        let phone = Phone::default();
        let (m, actions) = (model(), every());
        let mut agent = Agent::new(script);
        assert!(matches!(agent.start(request("Lösch die Notiz mit Milch", &m, &actions), &phone), Outcome::Confirm { .. }));
        let _ = agent.start(request("Wie spät ist es", &m, &actions), &phone);
        assert!(!agent.waiting());
        assert!(matches!(agent.confirm(true, &phone), Outcome::Failed { .. }));
        assert!(phone.ids().is_empty());
    }

    #[test]
    fn a_tool_that_is_not_on_offer_is_refused() {
        let script = Script::new(vec![calls(&[("timer_set", json!({"seconds": 60}))]), text("Das kann ich gerade nicht.")]);
        let phone = Phone::default();
        let m = model();
        let only_notes = [registry().get("note.add").unwrap()];
        let outcome = Agent::new(script.clone()).start(request("Timer eine Minute", &m, &only_notes), &phone);
        assert!(matches!(outcome, Outcome::Answer { .. }));
        assert!(phone.ids().is_empty());
        assert_eq!(script.sent()[0]["tools"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_model_that_never_stops_calling_tools_ends_the_turn() {
        let replies = (0..MAX_ROUNDS).map(|_| calls(&[("clock_time", json!({}))])).collect();
        let phone = Phone::default();
        let (m, actions) = (model(), every());
        let outcome = Agent::new(Script::new(replies)).start(request("Wie spät ist es", &m, &actions), &phone);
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
        let outcome = Agent::new(script).start(request("Hallo", &m, &actions), &phone);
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
        let outcome = Agent::new(script).start(request("Zehn Minuten Timer für Nudeln und mach das Licht an", &m, &actions), &phone);
        assert!(matches!(outcome, Outcome::Answer { .. }));
        assert_eq!(phone.ids(), ["timer.set", "flashlight.set"]);
    }

    #[test]
    fn the_history_is_bounded_and_carries_only_texts() {
        let script = Script::new(vec![text("Ja.")]);
        let phone = Phone::default();
        let (m, actions) = (model(), every());
        let mut history: Vec<Message> = (0..20).map(|i| Message::User { content: format!("u{i}") }).collect();
        history.push(Message::Tool { tool_call_id: "x".into(), content: "{}".into() });
        let mut r = request("Und jetzt?", &m, &actions);
        r.history = &history;
        let _ = run_declining(&mut Agent::new(script.clone()), r, &phone);
        let messages = script.sent()[0]["messages"].as_array().unwrap().clone();
        assert_eq!(messages.len(), 1 + MAX_HISTORY + 1);
        assert!(messages.iter().all(|m| m["role"] != "tool"));
        assert_eq!(messages[1]["content"], "u8");
    }
}
