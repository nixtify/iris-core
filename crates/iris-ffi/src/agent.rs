//! The agent across the boundary: the router decides where a request goes, the tool loop runs with the core's skills
//! and the phone's own actions, and the app carries the model requests ([`Http`]), adding the API key for the
//! provider's host. API keys never cross this boundary.

use crate::Phone;
use iris_agent::persona::Character;
use iris_agent::router::{self, Decision, Fallback, Mode, Route, Settings, Signals};
use iris_agent::{select, Agent, Earlier, Executor, Message, Options, Outcome};
use iris_core::actions::{registry, Checked};
use iris_core::{Engine, Reply, ReplyKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

mod reads;

#[derive(uniffi::Record)]
pub struct HttpHeader {
    pub name: String,
    pub value: String,
}

#[derive(uniffi::Record)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<HttpHeader>,
    pub body: Vec<u8>,
}

#[derive(uniffi::Record)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<HttpHeader>,
    pub body: Vec<u8>,
}

/// Carries the requests to the language model. Implemented by the app.
#[uniffi::export(callback_interface)]
pub trait Http: Send + Sync {
    /// Adds the API key of the provider whose host the URL names, and only for that host. Status 0: transport
    /// failure; 499: cancelled. Bound reads to 8 MiB, disable redirects, keep TLS validation.
    fn execute(&self, request: HttpRequest) -> HttpResponse;

    /// The same as `execute`, but hands the body to `sink` as it arrives (each read, in order) and returns the
    /// status and headers with an empty body. Stop reading and return when `sink.chunk` answers false. A host that
    /// cannot stream may read the whole body and hand it over in one piece.
    fn stream(&self, request: HttpRequest, sink: Arc<HttpSink>) -> HttpResponse;
}

/// Takes the body of a streamed response piece by piece ([`Http::stream`]).
#[derive(uniffi::Object)]
pub struct HttpSink(iris_cloud::Chunks);

#[uniffi::export]
impl HttpSink {
    /// The next bytes of the body. False: stop reading.
    pub fn chunk(&self, bytes: Vec<u8>) -> bool {
        (self.0)(&bytes)
    }
}

fn status(status: u16) -> iris_cloud::Result<()> {
    match status {
        0 => Err(iris_cloud::Error::Network),
        499 => Err(iris_cloud::Error::Cancelled),
        _ => Ok(()),
    }
}

fn request(r: iris_agent::HttpRequest) -> HttpRequest {
    HttpRequest { method: r.method, url: r.url, body: r.body, headers: r.headers.into_iter().map(|(name, value)| HttpHeader { name, value }).collect() }
}

fn response(r: HttpResponse) -> iris_agent::HttpResponse {
    iris_agent::HttpResponse { status: r.status, body: r.body, headers: r.headers.into_iter().map(|h| (h.name, h.value)).collect::<BTreeMap<_, _>>() }
}

pub(crate) struct HttpBridge(pub(crate) Arc<dyn Http>);

impl iris_agent::Transport for HttpBridge {
    fn execute(&self, r: iris_agent::HttpRequest) -> iris_cloud::Result<iris_agent::HttpResponse> {
        let r = self.0.execute(request(r));
        status(r.status)?;
        Ok(response(r))
    }

    fn stream(&self, r: iris_agent::HttpRequest, on_chunk: iris_cloud::Chunks) -> iris_cloud::Result<iris_agent::HttpResponse> {
        let r = self.0.stream(request(r), Arc::new(HttpSink(on_chunk)));
        status(r.status)?;
        Ok(response(r))
    }
}

/// What the app sends with a request (`agent_turn`).
#[derive(Deserialize)]
pub(crate) struct TurnJson {
    text: String,
    lang: String,
    /// The phone is online.
    online: bool,
    settings: Settings,
    #[serde(default)]
    options: OptionsJson,
    /// What the user let Iris keep about them.
    #[serde(default)]
    memory: String,
    /// Earlier user and assistant texts of this conversation, oldest first:
    /// `[{"role":"user"|"assistant","content","informed"?}]`.
    #[serde(default)]
    history: Vec<Earlier>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct OptionsJson {
    deny_data_collection: bool,
    /// "" (the model's default), "off", or a Venice effort level.
    reasoning: String,
    max_tokens: u32,
}

impl OptionsJson {
    fn options(&self) -> Option<Options> {
        Some(Options { deny_data_collection: self.deny_data_collection, reasoning: iris_cloud::plain::Reasoning::parse(&self.reasoning).ok()?, max_tokens: self.max_tokens })
    }
}

/// The answer of `agent_turn`, `agent_confirm`: the router's decision, the outcome of the tool loop and the replies
/// of the core's skills to what worked (with their cards).
#[derive(Serialize)]
struct TurnResult<'a> {
    #[serde(flatten)]
    outcome: Value,
    difficulty: router::Difficulty,
    reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    tier: Option<iris_agent::Tier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    /// What the app does after a failure: `local` (the local brain answers), `local_with_notice` (and the user is told
    /// the model could not be reached), `error` (the user is told; nothing is answered locally).
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback: Option<Fallback>,
    replies: Vec<Reply>,
    /// The answer may repeat words of others ([`Agent::informed`]); the app gives it back with the answer in `history`.
    informed: bool,
    /// Offered modules whose guidance had no room in the instruction, for the app's log.
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    guidance_left_out: &'a [String],
}

/// The agent of the app's conversation and what it needs for the next step of a waiting turn.
#[derive(Default)]
pub(crate) struct AgentSlot {
    pub(crate) http: Mutex<Option<Arc<dyn iris_agent::Transport>>>,
    /// Who speaks when it is not the standard pack with its standard dials.
    pub(crate) character: Mutex<Option<Character<'static>>>,
    turn: Mutex<Option<Waiting>>,
}

/// A turn that waits for the user's confirmation.
struct Waiting {
    agent: Agent,
    lang: String,
    mode: Mode,
    decision: Decision,
}

/// Carries out the checked calls of the model: the core's skills here, the phone's own actions through
/// [`Phone::call`]. A skill that asks a question cannot be answered inside the turn: the question goes back to the
/// model, which can ask the user in its answer.
struct Run<'a> {
    engine: &'a Mutex<Engine>,
    phone: &'a dyn Phone,
    lang: &'a str,
    replies: RefCell<Vec<Reply>>,
}

/// Hands one of the phone's own actions to it. An answer that is no JSON object: `failed`.
fn call(phone: &dyn Phone, action: &Checked) -> Value {
    let answer = phone.call(action.id.clone(), Value::Object(action.args.clone()).to_string());
    serde_json::from_str::<Value>(&answer).ok().filter(Value::is_object).unwrap_or_else(|| json!({"ok": false, "error": "failed"}))
}

impl Executor for Run<'_> {
    fn execute(&self, action: &Checked) -> Value {
        let Some(def) = registry().get(&action.id) else { return json!({"ok": false, "error": "unknown_tool"}) };
        if def.exec == "host" {
            return call(self.phone, action);
        }
        // the tool loop carries out an action that needs confirmation only after the user said yes: the skill does
        // not ask a second time
        let confirmed = def.confirm || def.risk.needs_confirmation();
        let reply = {
            let mut engine = self.engine.lock().unwrap();
            let reply = engine.execute_checked(action, self.lang, confirmed);
            if reply.kind == ReplyKind::Question {
                engine.cancel_question();
            }
            reply
        };
        let result = reply.tool_result();
        // "There is no timer." is a finished sentence, but nothing was done
        if result["ok"] == json!(true) {
            self.replies.borrow_mut().push(reply);
        }
        result
    }

    fn execute_reads(&self, actions: &[Checked]) -> Vec<Value> {
        reads::together(self.phone, actions)
    }

    fn resolve(&self, action: Checked) -> Result<Checked, Value> {
        self.engine.lock().unwrap().resolve(action, self.lang).map_err(|reply| reply.tool_result())
    }

    fn asks_first(&self, action: &Checked) -> bool {
        registry().get(&action.id).is_some_and(|def| def.exec == "host") && self.phone.asks_first(action.id.clone(), Value::Object(action.args.clone()).to_string())
    }
}

impl AgentSlot {
    /// Routes and, if the model is to answer, starts the turn. JSON as documented on `IrisCore::agent_turn`.
    pub(crate) fn turn(&self, engine: &Mutex<Engine>, phone: &Arc<dyn Phone>, request: &str) -> String {
        // a new request drops a turn that still waited: its action is not carried out
        let mut waiting = self.turn.lock().unwrap();
        *waiting = None;
        let Ok(r) = serde_json::from_str::<TurnJson>(request) else { return json!({"kind": "failed", "error": "protocol"}).to_string() };
        let (decision, clock, actions, likely) = {
            let engine = engine.lock().unwrap();
            let ranking = engine.ranking(&r.text, &r.lang);
            let signals = Signals { text: &r.text, lang: &r.lang, top: ranking.first(), open_question: engine.has_question(), online: r.online };
            // the previous request of the conversation, so that a follow-up keeps its tools
            let previous = r.history.iter().rev().find_map(|e| match &e.message {
                Message::User { content } => Some(engine.ranking(content, &r.lang)),
                _ => None,
            });
            let likely = select::likely(&ranking, previous.as_deref().unwrap_or_default());
            (router::route(&r.settings, &signals), engine.turn_clock(), engine.available_actions(), likely)
        };
        let Route::Agent { model, .. } = &decision.route else {
            let Route::Local { offline } = decision.route else { unreachable!() };
            return json!({"kind": "local", "offline": offline, "reason": decision.reason, "difficulty": decision.difficulty}).to_string();
        };
        let Some(transport) = self.http.lock().unwrap().clone() else {
            return finish(Outcome::Failed { error: "network".into(), done: Vec::new() }, &decision, r.settings.mode, Vec::new(), true, &[]);
        };
        let Some(options) = r.options.options() else {
            return finish(Outcome::Failed { error: "protocol".into(), done: Vec::new() }, &decision, r.settings.mode, Vec::new(), true, &[]);
        };
        let run = Run { engine, phone: phone.as_ref(), lang: &r.lang, replies: RefCell::new(Vec::new()) };
        let mut agent = Agent::new(transport);
        if let Some(character) = self.character.lock().unwrap().clone() {
            agent.speak_as(character);
        }
        let shown = phone.clone();
        let req = iris_agent::Request {
            lang: &r.lang,
            now_ms: clock.0,
            zone: &clock.1,
            model,
            options,
            memory: &r.memory,
            history: &r.history,
            text: &r.text,
            actions: &actions,
            likely: &likely,
            on_text: Some(Arc::new(move |text: &str| shown.agent_text(text.to_string()))),
        };
        let outcome = agent.start(req, &run);
        let (left_out, informed) = (agent.guidance_left_out().to_vec(), agent.informed());
        let replies = run.replies.into_inner();
        if agent.waiting() {
            *waiting = Some(Waiting { agent, lang: r.lang.clone(), mode: r.settings.mode, decision: decision.clone() });
        }
        finish(outcome, &decision, r.settings.mode, replies, informed, &left_out)
    }

    /// The user's answer to a confirmation. Without a waiting turn: `{"kind":"failed","error":"protocol"}`.
    pub(crate) fn confirm(&self, engine: &Mutex<Engine>, phone: &dyn Phone, yes: bool) -> String {
        let mut slot = self.turn.lock().unwrap();
        let Some(mut w) = slot.take() else { return json!({"kind": "failed", "error": "protocol"}).to_string() };
        let run = Run { engine, phone, lang: &w.lang, replies: RefCell::new(Vec::new()) };
        let outcome = w.agent.confirm(yes, &run);
        let replies = run.replies.into_inner();
        let result = finish(outcome, &w.decision, w.mode, replies, w.agent.informed(), w.agent.guidance_left_out());
        if w.agent.waiting() {
            *slot = Some(w);
        }
        result
    }

    pub(crate) fn cancel(&self) {
        *self.turn.lock().unwrap() = None;
    }

    pub(crate) fn waiting(&self) -> bool {
        self.turn.lock().unwrap().is_some()
    }
}

fn finish(outcome: Outcome, decision: &Decision, mode: Mode, replies: Vec<Reply>, informed: bool, guidance_left_out: &[String]) -> String {
    let fallback = match &outcome {
        Outcome::Failed { error, .. } => Some(router::on_failure(mode, iris_agent::Error::from_code(error).unwrap_or(iris_agent::Error::Protocol))),
        _ => None,
    };
    let (tier, model) = match &decision.route {
        Route::Agent { tier, model } => (Some(*tier), Some(model.model.clone())),
        Route::Local { .. } => (None, None),
    };
    let result = TurnResult { outcome: serde_json::to_value(&outcome).unwrap_or_default(), difficulty: decision.difficulty, reason: decision.reason, tier, model, fallback, replies, informed, guidance_left_out };
    serde_json::to_string(&result).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_names_left_out_guidance_only_when_there_is_some() {
        let decision = Decision { route: Route::Local { offline: false }, difficulty: router::Difficulty::Normal, reason: "ai" };
        let result = |left_out: &[String]| {
            let answer = Outcome::Answer { text: "Ja.".into(), done: Vec::new(), truncated: false };
            serde_json::from_str::<Value>(&finish(answer, &decision, Mode::OnlyAi, Vec::new(), false, left_out)).unwrap()
        };
        assert!(result(&[]).get("guidance_left_out").is_none());
        assert_eq!(result(&["weather".into()])["guidance_left_out"], json!(["weather"]));
    }
}
