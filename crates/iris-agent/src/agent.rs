//! The tool loop: model, checked tool calls, confirmation, results, until the model answers in text.

use crate::guidance;
use crate::history::{self, Earlier};
use crate::prompt;
use crate::select;
use crate::stream::TextSink;
use crate::provider::{self, Message, Options, ToolCall, MAX_TOOL_CALLS};
use crate::tier::ModelRef;
use crate::veil::{self, Privacy, Veil};
use crate::Error;
use iris_cloud::Transport;
use iris_core::actions::{Action, Checked};
use iris_core::tool::{self, Risk, Tool};
use jiff::Zoned;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::sync::Arc;

mod calls;

use calls::{answer_calls, run, tell};

/// Most model calls in one turn. A model that keeps calling tools without answering ends the turn.
pub const MAX_ROUNDS: usize = 6;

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
    pub history: &'a [Earlier],
    pub text: &'a str,
    /// The actions on offer: the ones the host can carry out now.
    pub actions: &'a [&'a Action],
    /// The modules the local network finds likely ([`select::likely`]). Their tools and the base modules' are sent at
    /// first; the model loads any other module of `actions` with `load_module`.
    pub likely: &'a [String],
    /// Streams each model reply: gets the text written so far, whole each time. Text before a tool call is shown too
    /// and replaced by the next reply's. `None`: the replies come whole.
    pub on_text: Option<TextSink>,
    /// The names the model must not read ([`crate::veil`]). `None`: it reads everything as it is.
    pub privacy: Option<&'a Privacy>,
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
    /// Something an action returned or a lookup found is among the messages, or an earlier answer that may repeat such a
    /// thing. It may hold words of other people.
    results: bool,
    /// [`Session::results`] when the model was last asked: whether it knew such words when it made the queued calls.
    informed: bool,
    veil: Option<Veil>,
}

/// The agent of one conversation: at most one turn at a time, which may wait for a confirmation.
pub struct Agent {
    transport: Arc<dyn Transport>,
    session: Option<Session>,
    guidance: guidance::Source,
    left_out: Vec<String>,
    informed: bool,
}

impl Agent {
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self { transport, session: None, guidance: guidance::of, left_out: Vec::new(), informed: true }
    }

    /// Starts a turn. A turn that still waited for a confirmation is dropped: its action is not carried out.
    pub fn start(&mut self, request: Request, executor: &dyn Executor) -> Outcome {
        self.session = None;
        self.left_out.clear();
        self.informed = true;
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
        let mut veil = request.privacy.map(|p| Veil::new(p, request.lang));
        let memory = veil.as_mut().map(|v| v.hide(request.memory));
        let mut system = prompt::system(request.lang, &now, &guidance.text, memory.as_deref().unwrap_or(request.memory));
        if let Some(veil) = &veil {
            system.push_str("\n\n");
            system.push_str(veil.rule());
        }
        let mut messages = vec![Message::System { content: system }];
        let (earlier, informed) = history::sent(request.history);
        messages.extend(earlier);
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
            results: informed,
            informed,
            veil,
        });
        self.drive(executor)
    }

    /// The offered modules of the last turn whose guidance had no room in the instruction
    /// ([`guidance::MAX_OFFERED_TOKENS`]): their ids, for the log.
    pub fn guidance_left_out(&self) -> &[String] {
        &self.left_out
    }

    /// Whether the model's last reply may repeat words of others: it had read a result in this turn, or the turn began
    /// with an answer of which that is true. For [`Outcome::Confirm`]: whether the question may, which names what was looked
    /// up although the model has not read it. The host keeps it with the answer and gives it back ([`Earlier::informed`]).
    pub fn informed(&self) -> bool {
        self.informed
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
            if let Some((confirm, informed)) = answer_calls(s, executor) {
                self.informed = informed;
                return confirm;
            }
            if s.rounds >= MAX_ROUNDS {
                let done = std::mem::take(&mut s.done);
                self.session = None;
                return failed(Error::Steps, done);
            }
            s.rounds += 1;
            s.informed = s.results;
            self.informed = s.informed;
            let mut sent = s.tools.clone();
            sent.extend(select::load_tool(&s.loadable, &s.lang));
            let (transport, m) = (self.transport.as_ref(), &s.model);
            let reply = veil::around(s.veil.as_mut(), &s.messages, s.on_text.clone(), |messages, on_text| match on_text {
                Some(sink) => provider::complete_streaming(transport, &m.provider, &m.model, messages, &sent, &s.options, sink),
                None => provider::complete(transport, &m.provider, &m.model, messages, &sent, &s.options),
            });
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

fn failed(error: Error, done: Vec<Done>) -> Outcome {
    Outcome::Failed { error: error.to_string(), done }
}

#[cfg(test)]
mod tests;
