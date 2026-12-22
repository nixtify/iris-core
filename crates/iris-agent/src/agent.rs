//! The tool loop: model, checked tool calls, confirmation, results, until the model answers in text.

use crate::days;
use crate::guidance;
use crate::persona::{self, Character};
use crate::prompt;
use crate::select;
use crate::stream::TextSink;
use crate::provider::{self, Message, Options, ToolCall, MAX_TOOL_CALLS};
use crate::tier::ModelRef;
use crate::Error;
use iris_cloud::Transport;
use iris_core::actions::{registry, Action, Checked, Rejection};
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

    /// Carries out calls that only look something up on the host and wait for nobody: one result per action, in the
    /// order of `actions`. A host whose lookups may overlap can carry them out at the same time; by default they run
    /// one after the other.
    fn execute_reads(&self, actions: &[Checked]) -> Vec<Value> {
        actions.iter().map(|a| self.execute(a)).collect()
    }

    /// Looks up what an action that waits for the user's yes is about, before the user is asked, and changes nothing: the
    /// question then names the real thing, and `execute` acts on it alone. The error is the result the model reads; the
    /// user is not asked. By default the action stays as the model made it.
    fn resolve(&self, action: Checked) -> Result<Checked, Value> {
        Ok(action)
    }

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
    /// The modules the local network finds likely ([`select::likely`]). Their tools and the base modules' are sent at
    /// first; the model loads any other module of `actions` with `load_module`.
    pub likely: &'a [String],
    /// Streams each model reply: gets the text written so far, whole each time. Text before a tool call is shown too
    /// and replaced by the next reply's. `None`: the replies come whole.
    pub on_text: Option<TextSink>,
}

/// An action that was carried out in this turn.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Done {
    pub id: String,
    /// The action's own risk: whether it only looked something up or changed something.
    pub risk: Risk,
    pub args: Map<String, Value>,
    pub result: Value,
}

/// How a turn ended, or where it waits.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    /// The model answered in text. `done`: the actions carried out on the way.
    Answer { text: String, done: Vec<Done>, truncated: bool },
    /// The model wants an action the user must confirm first ([`Agent::confirm`]). `args` name what it is really about
    /// ([`Checked::shown`]), whatever the model called it.
    Confirm { id: String, args: Map<String, Value>, risk: Risk, done: Vec<Done> },
    /// The turn ended without an answer. `error` is a stable code ([`Error`]).
    Failed { error: String, done: Vec<Done> },
}

struct Session {
    model: ModelRef,
    options: Options,
    lang: String,
    /// The tools sent to the model; `load_module` adds to them.
    tools: Vec<Tool>,
    /// Every tool of the turn's actions, sent or not.
    all: Vec<Tool>,
    /// Modules not sent yet, with their function names.
    loadable: Vec<(String, Vec<String>)>,
    allowed: Vec<String>,
    guidance: guidance::Source,
    on_text: Option<TextSink>,
    now: Zoned,
    messages: Vec<Message>,
    /// Calls of the model's last reply that are not answered yet.
    queue: VecDeque<ToolCall>,
    /// How many calls of that reply may still be carried out ([`MAX_TOOL_CALLS`] at first).
    left: usize,
    /// The call that waits for the user's confirmation, with its checked values.
    waiting: Option<(ToolCall, Checked)>,
    rounds: usize,
    done: Vec<Done>,
    /// Something an action returned or a lookup found is among the messages. It may hold words of other people.
    results: bool,
    /// [`Session::results`] when the model was last asked: whether it knew such words when it made the queued calls.
    informed: bool,
}

/// The agent of one conversation: at most one turn at a time, which may wait for a confirmation.
pub struct Agent {
    transport: Arc<dyn Transport>,
    session: Option<Session>,
    guidance: guidance::Source,
    left_out: Vec<String>,
    character: Character<'static>,
}

impl Agent {
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self { transport, session: None, guidance: guidance::of, left_out: Vec::new(), character: Character::new(persona::standard()) }
    }

    /// Who speaks from the next turn on; the standard pack with its dials on their defaults without this. A turn that
    /// waits for a confirmation goes on as the character it began with.
    pub fn speak_as(&mut self, character: Character<'static>) {
        self.character = character;
    }

    /// Starts a turn. A turn that still waited for a confirmation is dropped: its action is not carried out.
    pub fn start(&mut self, request: Request, executor: &dyn Executor) -> Outcome {
        self.session = None;
        self.left_out.clear();
        let Some(now) = prompt::clock(request.now_ms, request.zone) else {
            return failed(Error::Protocol, Vec::new());
        };
        let all = tool::tools(request.actions, request.lang);
        let offered = select::offered(request.actions, request.likely);
        let tools = tool::tools(&offered, request.lang);
        let loadable = select::loadable(request.actions, &tools);
        // a call of an available tool that was not sent is checked like any other: it could have been sent
        let allowed = all.iter().map(|t| t.id.clone()).collect();
        let guidance = guidance::offered_from(self.guidance, &offered, request.likely);
        self.left_out = guidance.left_out;
        let mut messages = vec![Message::System { content: prompt::system_as(&self.character, request.lang, &now, &guidance.text, request.memory) }];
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
            lang: request.lang.to_string(),
            tools,
            all,
            loadable,
            allowed,
            guidance: self.guidance,
            on_text: request.on_text,
            now,
            messages,
            queue: VecDeque::new(),
            left: 0,
            waiting: None,
            rounds: 0,
            done: Vec::new(),
            results: false,
            informed: false,
        });
        self.drive(executor)
    }

    /// The offered modules of the last turn whose guidance had no room in the instruction
    /// ([`guidance::MAX_OFFERED_TOKENS`]): their ids, for the log.
    pub fn guidance_left_out(&self) -> &[String] {
        &self.left_out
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
            tell(session, &call, &json!({"ok": false, "error": "declined"}));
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
            if let Some(confirm) = answer_calls(s, executor) {
                return confirm;
            }
            if s.rounds >= MAX_ROUNDS {
                let done = std::mem::take(&mut s.done);
                self.session = None;
                return failed(Error::Steps, done);
            }
            s.rounds += 1;
            s.informed = s.results;
            let mut sent = s.tools.clone();
            sent.extend(select::load_tool(&s.loadable, &s.lang));
            let (transport, m) = (self.transport.as_ref(), &s.model);
            let reply = match &s.on_text {
                Some(sink) => provider::complete_streaming(transport, &m.provider, &m.model, &s.messages, &sent, &s.options, sink.clone()),
                None => provider::complete(transport, &m.provider, &m.model, &s.messages, &sent, &s.options),
            };
            let reply = match reply {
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
            s.left = MAX_TOOL_CALLS;
        }
    }
}

/// What becomes of one call of the model.
enum Step {
    /// Not carried out; the model gets this result.
    Refuse(Value),
    Load,
    /// Looks something up on the host: may run together with the lookups next to it.
    Read(Checked),
    Run(Checked),
    /// Waits for the user's yes.
    Confirm(Checked, Risk),
}

/// Answers the queued calls in their order, each with exactly one result. Lookups that follow each other directly are
/// one group; every other call is a border that nothing crosses, so what stands before an action is finished before it
/// runs. An error or a no concerns only its own call. Stops at a call that needs the user's yes: the calls behind it
/// stay queued.
fn answer_calls(s: &mut Session, executor: &dyn Executor) -> Option<Outcome> {
    let mut reads = Vec::new();
    while let Some(call) = s.queue.pop_front() {
        let step = step(s, &call, executor);
        if !matches!(step, Step::Read(_)) {
            run_reads(s, std::mem::take(&mut reads), executor);
        }
        match step {
            Step::Read(checked) => reads.push((call, checked)),
            Step::Refuse(result) => tell(s, &call, &result),
            Step::Load => {
                let result = load(s, &call.function.arguments);
                tell(s, &call, &result);
            }
            Step::Run(checked) => run(s, &call, checked, executor),
            Step::Confirm(checked, risk) => {
                let outcome = Outcome::Confirm { id: checked.id.clone(), args: checked.shown(), risk, done: s.done.clone() };
                s.waiting = Some((call, checked));
                return Some(outcome);
            }
        }
    }
    run_reads(s, reads, executor);
    None
}

/// Checks the next call and decides what becomes of it. Nothing is carried out here.
fn step(s: &mut Session, call: &ToolCall, executor: &dyn Executor) -> Step {
    if s.left == 0 {
        return Step::Refuse(json!({"ok": false, "error": "too_many_calls"}));
    }
    s.left -= 1;
    if call.function.name == select::LOAD {
        return Step::Load;
    }
    let checked = match registry().check_call(&call.function.name, &call.function.arguments, &s.allowed, &s.now) {
        Ok(checked) => checked,
        Err(rejection) => return Step::Refuse(refusal(&rejection)),
    };
    let tool = s.all.iter().find(|t| t.id == checked.id);
    let risk = tool.map_or(Risk::Act, |t| t.risk);
    let action = registry().get(&checked.id);
    let after_results = s.informed && action.is_some_and(|a| a.confirm_after_results);
    if after_results || tool.is_some_and(|t| t.confirm) || executor.asks_first(&checked) {
        return match executor.resolve(checked) {
            Ok(checked) => Step::Confirm(checked, risk),
            Err(result) => {
                // it can offer choices that quote other people, such as the beginning of a notification
                s.results = true;
                Step::Refuse(result)
            }
        };
    }
    if action.is_some_and(|a| a.exec == "host") && risk == Risk::Read {
        Step::Read(checked)
    } else {
        Step::Run(checked)
    }
}

/// Adds the tools of the modules a `load_module` call asks for; the result names them and carries the modules' guidance.
/// Unknown or already loaded modules: `not_found`.
fn load(s: &mut Session, arguments: &str) -> Value {
    let Some(asked) = select::requested(arguments) else { return json!({"ok": false, "error": "invalid"}) };
    // a module named twice is loaded once: a request may hold a tool only once
    let mut wanted: Vec<String> = Vec::new();
    for m in asked {
        if !wanted.contains(&m) {
            wanted.push(m);
        }
    }
    if wanted.is_empty() || wanted.iter().any(|m| !s.loadable.iter().any(|(l, _)| l == m)) {
        return json!({"ok": false, "error": "not_found"});
    }
    let mut names = Vec::new();
    let mut guidance = Map::new();
    for m in &wanted {
        for t in s.all.iter().filter(|t| t.id.split('.').next() == Some(m.as_str())) {
            names.push(t.name.clone());
            s.tools.push(t.clone());
        }
        if let Some(text) = (s.guidance)(m) {
            guidance.insert(m.clone(), json!(text));
        }
    }
    s.loadable.retain(|(l, _)| !wanted.contains(l));
    let mut result = json!({"ok": true, "tools": names});
    if !guidance.is_empty() {
        result["guidance"] = Value::Object(guidance);
    }
    result
}

fn run(s: &mut Session, call: &ToolCall, checked: Checked, executor: &dyn Executor) {
    let result = executor.execute(&checked);
    finished(s, call, checked, result);
}

/// Carries out a group of lookups. Their results are kept in the order of the calls, whichever finished first.
fn run_reads(s: &mut Session, reads: Vec<(ToolCall, Checked)>, executor: &dyn Executor) {
    if reads.is_empty() {
        return;
    }
    let (calls, actions): (Vec<ToolCall>, Vec<Checked>) = reads.into_iter().unzip();
    // every call gets a result, whatever the executor returns
    let results = executor.execute_reads(&actions).into_iter().chain(std::iter::repeat_with(|| json!({"ok": false, "error": "failed"})));
    for ((call, checked), result) in calls.iter().zip(actions).zip(results) {
        finished(s, call, checked, result);
    }
}

fn finished(s: &mut Session, call: &ToolCall, checked: Checked, result: Value) {
    tell(s, call, &result);
    s.results = true;
    let risk = registry().get(&checked.id).map_or(Risk::Act, |a| a.risk);
    s.done.push(Done { id: checked.id, risk, args: checked.args, result });
}

/// What the model reads about a call that did not pass the check: the reason and, where one argument or entry is at
/// fault, its place.
fn refusal(rejection: &Rejection) -> Value {
    let mut result = json!({"ok": false, "error": rejection.reason.code()});
    if let Some(at) = &rejection.at {
        result["at"] = json!(at);
    }
    result
}

/// Answers a call: the model reads `result` with the days beside its dates ([`days::named`]). Every result passes here,
/// so none goes without them; what the app gets ([`Done`]) stays as it was.
fn tell(s: &mut Session, call: &ToolCall, result: &Value) {
    let content = days::named(result, s.now.date()).to_string();
    s.messages.push(Message::Tool { tool_call_id: call.id.clone(), content });
}

fn failed(error: Error, done: Vec<Done>) -> Outcome {
    Outcome::Failed { error: error.to_string(), done }
}

#[cfg(test)]
mod tests;
