//! The agent across the boundary: the router decides where a request goes, the tool loop runs with the core's skills
//! and the phone's own actions, and what waits for the user's yes stays open over the turns of the conversation.

use crate::{History, Phone};
use iris_agent::persona::Character;
use iris_agent::router::{self, Decision, Fallback, Mode, Route, Settings, Signals};
use iris_agent::{select, Agent, Begun, Desk, Earlier, Inbox, Message, Options, Outcome, Privacy, Provider, Question, Refused, Said, Spent};
use iris_core::{Engine, Reply, StepId};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

mod drafts;
mod events;
mod gate;
mod http;
mod reads;
mod run;
mod running;

use gate::Gate;
pub(crate) use http::HttpBridge;
pub use http::{Http, HttpHeader, HttpRequest, HttpResponse, HttpSink};
use run::Run;
pub use running::Interjection;
use running::Running;

/// What the app sends with a request (`agent_turn`). Its settings and options refuse a field they do not know: one that
/// an earlier version had would otherwise seem to count.
#[derive(Deserialize)]
pub(crate) struct TurnJson {
    /// The app's name for this call: its events carry it.
    #[serde(default)]
    turn: String,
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
    /// The place of this message in the core's history ([`History::apply`], `asked`). The earlier texts are then read
    /// there, and `history` is not used.
    #[serde(default)]
    said: Option<i64>,
    /// The names of the phone the model must not read: `{"contacts":[…],"places":[…]}`. Missing: nothing is hidden.
    #[serde(default)]
    privacy: Option<Privacy>,
    /// Who speaks: `{"id","address","dials":{"<id>":<step>}}` ([`Character::chosen`]).
    #[serde(default)]
    persona: Value,
    /// When the conversation began, in milliseconds since 1970: "undo" does not reach back further. Without it the engine
    /// goes on with what it knows.
    #[serde(default)]
    began_at: Option<i64>,
    /// The user speaks and the answer is read aloud.
    #[serde(default)]
    spoken: bool,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct OptionsJson {
    deny_data_collection: bool,
    max_tokens: u32,
}

/// The answer of `agent_turn`, `agent_confirm`: the router's decision, the outcome of the tool loop and the replies
/// of the core's skills to what worked (with their cards).
#[derive(Serialize)]
struct TurnResult<'a> {
    #[serde(flatten)]
    outcome: &'a Outcome,
    difficulty: router::Difficulty,
    reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<&'a str>,
    /// Who was asked; the app says it with what it keeps of the answer ([`History::apply`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    provider: Option<&'a Provider>,
    /// How much the model thought: `off`, `on` or a level. Missing: it cannot, or nobody told it.
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning: Option<&'a str>,
    /// The level the user fixed and this model does not have; `reasoning` is `off` then.
    #[serde(skip_serializing_if = "Option::is_none")]
    unknown_level: Option<&'a str>,
    /// What the app does after a failure: `local` (the local brain answers), `local_with_notice` (and the user is told
    /// the model could not be reached), `error` (the user is told; nothing is answered locally).
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback: Option<Fallback>,
    replies: Vec<Reply>,
    /// Only of an answer: it ends with a question.
    #[serde(skip_serializing_if = "Option::is_none")]
    expects_reply: Option<bool>,
    /// The answer may repeat words of others ([`Agent::informed`]); the app gives it back with the answer in `history`.
    informed: bool,
    /// Offered modules whose guidance had no room in the instruction, for the app's log.
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    guidance_left_out: &'a [String],
    /// What the model was asked since the last result ([`Agent::spent`]).
    usage: &'a Spent,
    /// What the app noted about the kept answers the model was told of ([`History::apply`], `marks`).
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    history_marks: &'a [String],
}

/// The agent of the app's conversation, and what waits for the user in it.
#[derive(Default)]
pub(crate) struct AgentSlot {
    pub(crate) http: Mutex<Option<Arc<dyn iris_agent::Transport>>>,
    desk: Arc<Desk>,
    gate: Gate,
    previews: Mutex<drafts::Previews>,
    running: Running,
    /// The turn behind each open confirmation, by its id.
    turns: Mutex<HashMap<String, Turn>>,
}

/// How a turn was routed: what its result says, also when it goes on after the user's answer.
#[derive(Clone)]
struct Turn {
    lang: String,
    mode: Mode,
    decision: Decision,
    /// What it changes, for "undo".
    step: StepId,
    /// Of the earlier answers the model was told ([`TurnResult::history_marks`]).
    marks: Vec<String>,
}

impl Turn {
    /// The turn behind a draft that has outlived it: the app was restarted.
    fn of_a_draft(lang: &str) -> Self {
        let decision = Decision { route: Route::Local { offline: false }, difficulty: router::Difficulty::Normal, reason: "draft" };
        Self { lang: lang.to_string(), mode: Mode::OnlyAi, decision, step: StepId::default(), marks: Vec::new() }
    }
}

impl AgentSlot {
    /// Routes and, if the model is to answer, runs the turn. JSON as documented on `IrisCore::agent_turn`.
    pub(crate) fn turn(&self, engine: &Mutex<Engine>, phone: &Arc<dyn Phone>, kept: Option<&History>, request: &str) -> String {
        let request: Option<TurnJson> = serde_json::from_str(request).ok();
        let turn = self.running.begin(request.as_ref().map_or("", |r| &r.turn));
        let _pass = self.gate.enter();
        // whatever becomes of this request: Iris's last question is not the last thing said any more
        let now = phone.now_ms();
        let begun = self.desk.begin(now);
        let result = match request {
            Some(r) => self.routed(engine, phone, kept, &r, begun, now, &turn.inbox),
            None => unasked("protocol"),
        };
        self.with_open(with_unheard(result, &turn.inbox), phone.as_ref())
    }

    /// The user says `text` while the call `turn` runs.
    pub(crate) fn interject(&self, turn: &str, text: &str) -> Said {
        self.running.find(turn).map_or(Said::Refused, |inbox| inbox.say(text))
    }

    /// The user stops the call `turn`. Whether it still ran.
    pub(crate) fn stop(&self, turn: &str) -> bool {
        self.running.find(turn).is_some_and(|inbox| inbox.stop())
    }

    #[allow(clippy::too_many_arguments)]
    fn routed(&self, engine: &Mutex<Engine>, phone: &Arc<dyn Phone>, kept: Option<&History>, r: &TurnJson, begun: Begun, now: i64, inbox: &Inbox) -> Value {
        // read before the engine is taken: the file may make us wait
        let told = kept.zip(r.said).map(|(kept, place)| (kept, kept.told(place, &r.lang)));
        let mut history = told.as_ref().map_or(&r.history[..], |(_, told)| &told.history);
        let (decision, zone, actions, likely, step) = {
            let mut engine = engine.lock().unwrap();
            if let Some(at) = r.began_at {
                engine.conversation_began(at);
            }
            let ranking = engine.ranking(&r.text, &r.lang);
            let signals = Signals {
                text: &r.text,
                lang: &r.lang,
                top: ranking.first(),
                open_question: engine.has_question(),
                open_confirmation: self.desk.waits(now),
                repeat: engine.can_repeat(&r.text, &r.lang),
                online: r.online,
            };
            // the previous request of the conversation, so that a follow-up keeps its tools
            let previous = history.iter().rev().find_map(|e| match &e.message {
                Message::User { content } => Some(engine.ranking(content, &r.lang)),
                _ => None,
            });
            let likely = select::likely(&ranking, previous.as_deref().unwrap_or_default());
            (router::route(&r.settings, &signals), engine.turn_clock().1, engine.available_actions(), likely, engine.begin_step())
        };
        let mut marks = Vec::new();
        if let (Route::Agent { model, .. }, Some((kept, told))) = (&decision.route, &told) {
            if kept.sending(told, &model.provider) {
                marks.clone_from(&told.marks);
            } else {
                history = &[];
            }
        }
        let turn = Turn { lang: r.lang.clone(), mode: r.settings.mode, decision, step, marks };
        // a stop that came while the call waited also holds for one that the tool loop never sees
        let unless_stopped = |result: Value| if inbox.close_unless_stopped() { result } else { finish(&Outcome::Stopped { text: None, done: Vec::new() }, &turn, Vec::new(), false, &[], &Spent::default()) };
        let (model, level) = match &turn.decision.route {
            Route::Agent { model, level } => (model.clone(), level.clone()),
            Route::Local { offline } => return unless_stopped(json!({"kind": "local", "offline": offline, "reason": turn.decision.reason, "difficulty": turn.decision.difficulty, "usage": Spent::default()})),
        };
        let failed = |error: &str| finish(&Outcome::Failed { error: error.into(), done: Vec::new() }, &turn, Vec::new(), true, &[], &Spent::default());
        let Some(mut agent) = self.agent() else { return unless_stopped(failed("network")) };
        let options = Options { deny_data_collection: r.options.deny_data_collection, thinks: level.thinks(), reasoning: level.reasoning, max_tokens: r.options.max_tokens };
        let (character, fell_back) = Character::chosen(&r.persona);
        agent.speak_as(character);
        agent.report_to(events::to(phone, &r.turn, &r.lang));
        agent.listen_to(inbox.clone());
        let request = iris_agent::Request {
            begun,
            lang: &r.lang,
            zone: &zone,
            model: &model,
            options,
            memory: &r.memory,
            history,
            text: &r.text,
            actions: &actions,
            likely: &likely,
            privacy: r.privacy.as_ref(),
            spoken: r.spoken,
        };
        let run = Run::new(engine, phone, inbox, &r.lang, step, self);
        let outcome = agent.start(request, &run);
        let mut result = self.ended(outcome, turn, &agent, run);
        if !fell_back.is_empty() {
            result["persona_fallback"] = json!(fell_back);
        }
        result
    }

    /// The user's direct answer to an open confirmation, by its id.
    pub(crate) fn confirm(&self, engine: &Mutex<Engine>, phone: &Arc<dyn Phone>, id: &str, yes: bool, call: &str) -> String {
        let turn = self.running.begin(call);
        let call = Call { name: call, inbox: &turn.inbox };
        let result = if yes { self.ticked(engine, phone, id, &call) } else { self.declined(engine, phone, id, &call) };
        let result = result.unwrap_or_else(|refused| unasked(&refused.to_string()));
        self.with_open(with_unheard(result, call.inbox), phone.as_ref())
    }

    /// The tick counts from now on, also while a turn runs: that turn cannot decide about the action any more, and the
    /// action is carried out right after it.
    fn ticked(&self, engine: &Mutex<Engine>, phone: &Arc<dyn Phone>, id: &str, call: &Call) -> Result<Value, Refused> {
        self.reachable()?;
        let tick = self.gate.announce();
        self.desk.tick(id, phone.now_ms())?;
        let _pass = tick.enter();
        self.goes_on(engine, phone, call, self.turn_of(id), |agent, run| agent.carry_out(id, run))
    }

    /// The question is closed from now on; the model gets to answer after the running turn.
    fn declined(&self, engine: &Mutex<Engine>, phone: &Arc<dyn Phone>, id: &str, call: &Call) -> Result<Value, Refused> {
        self.reachable()?;
        let closed = self.desk.close(id)?;
        self.dismissing(closed.draft());
        let turn = self.turn_of(id);
        let _pass = self.gate.enter();
        let result = self.goes_on(engine, phone, call, turn.or_else(|| self.turn_of(id)), |agent, run| Ok(agent.decline(closed, run)));
        // when the draft could not be dropped it is asked about again
        self.dismissing(None);
        result
    }

    /// Goes on with a turn that waited for the user, as `call` from here on.
    fn goes_on(&self, engine: &Mutex<Engine>, phone: &Arc<dyn Phone>, call: &Call, turn: Option<Turn>, answer: impl FnOnce(&mut Agent, &Run) -> Result<Outcome, Refused>) -> Result<Value, Refused> {
        // a question is only ever asked by a turn that is on record, with somebody to carry its requests
        let (Some(mut turn), Some(mut agent)) = (turn, self.agent()) else { return Err(Refused::NotFound) };
        turn.step = {
            let mut engine = engine.lock().unwrap();
            let new = engine.begin_step();
            engine.go_on(turn.step, new)
        };
        let lang = turn.lang.clone();
        agent.report_to(events::to(phone, call.name, &lang));
        agent.listen_to(call.inbox.clone());
        let run = Run::new(engine, phone, call.inbox, &lang, turn.step, self);
        let outcome = answer(&mut agent, &run)?;
        Ok(self.ended(outcome, turn, &agent, run))
    }

    /// Closes an open confirmation; nobody answers.
    pub(crate) fn cancel(&self, phone: &dyn Phone, id: &str) -> String {
        let result = match self.desk.close(id) {
            Ok(closed) => match closed.draft().and_then(|draft| self.discard(draft)) {
                Some(result) => json!({"kind": "cancelled", "result": result}),
                None => json!({"kind": "cancelled"}),
            },
            Err(refused) => failure(&refused.to_string()),
        };
        self.with_open(result, phone)
    }

    /// Everything that waits for the user, oldest first.
    pub(crate) fn open(&self, phone: &dyn Phone) -> Vec<Question> {
        self.desk.questions(phone.now_ms())
    }

    /// Before an answer to a question counts: somebody has to carry the turn on. Otherwise the question would be left as
    /// answered, with nobody to act on it.
    fn reachable(&self) -> Result<(), Refused> {
        self.agent().map(drop).ok_or(Refused::NotFound)
    }

    /// `None`: the app has not said who carries the requests.
    fn agent(&self) -> Option<Agent> {
        let transport = self.http.lock().unwrap_or_else(PoisonError::into_inner).clone()?;
        Some(Agent::new(transport, self.desk.clone()))
    }

    fn turns(&self) -> MutexGuard<'_, HashMap<String, Turn>> {
        self.turns.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn turn_of(&self, id: &str) -> Option<Turn> {
        self.turns().get(id).cloned()
    }

    /// The turn's result. A turn that ends with a question is kept for the answer to it.
    fn ended(&self, outcome: Outcome, mut turn: Turn, agent: &Agent, run: Run) -> Value {
        // after a failure the phone may still answer, and then what it said before is still the last thing said
        if !matches!(outcome, Outcome::Failed { .. }) {
            run.engine.lock().unwrap().answered_elsewhere();
        }
        turn.step = run.step.get();
        let mut result = finish(&outcome, &turn, run.replies.into_inner(), agent.informed(), agent.guidance_left_out(), agent.spent());
        if let Some(back) = run.drafting.abandoned.into_inner() {
            result["abandoned"] = back;
        }
        let now = run.phone.now_ms();
        self.sync_draft(run.engine, now, &turn.lang);
        let mut engine = run.engine.lock().unwrap();
        self.turns().retain(|id, _| self.desk.holds(id));
        self.keep_step(&mut engine, now, || turn.clone());
        let mut turns = self.turns();
        if let Outcome::Confirm { question, .. } = outcome {
            // asked once more: what is done after the yes still belongs to the request that asked first
            turn.step = turns.get(&question.id).map_or(turn.step, |first| engine.go_on(first.step, turn.step));
            turns.insert(question.id, turn);
        }
        // no other turn runs, so what does not wait here is over
        let waiting: Vec<StepId> = turns.values().map(|turn| turn.step).collect();
        engine.settle(&waiting);
        result
    }

    fn with_open(&self, mut result: Value, phone: &dyn Phone) -> String {
        result["open"] = json!(self.open(phone));
        result.to_string()
    }
}

/// A call of the app that goes on with an earlier turn.
struct Call<'a> {
    /// The app's name for it.
    name: &'a str,
    inbox: &'a Inbox,
}

/// `result` of a turn that is over, with the sentences the user said into it and that nothing came of, because it failed.
/// After a sentence the phone does not answer in the model's place: it would carry out what the sentence may have taken back.
fn with_unheard(mut result: Value, inbox: &Inbox) -> Value {
    if inbox.took() && !result["fallback"].is_null() {
        result["fallback"] = json!(Fallback::Error);
    }
    let unheard = inbox.end();
    if !unheard.is_empty() {
        result["unheard"] = json!(unheard);
    }
    result
}

fn failure(error: &str) -> Value {
    json!({"kind": "failed", "error": error})
}

/// A failure of `agent_turn` or `agent_confirm` before any model was asked.
fn unasked(error: &str) -> Value {
    json!({"kind": "failed", "error": error, "usage": Spent::default()})
}

fn finish(outcome: &Outcome, turn: &Turn, replies: Vec<Reply>, informed: bool, guidance_left_out: &[String], usage: &Spent) -> Value {
    let fallback = match outcome {
        Outcome::Failed { error, .. } => Some(router::on_failure(turn.mode, iris_agent::Error::from_code(error).unwrap_or(iris_agent::Error::Protocol))),
        _ => None,
    };
    let expects_reply = match outcome {
        Outcome::Answer { text, .. } => Some(events::asks(text)),
        _ => None,
    };
    let (model, provider, reasoning, unknown_level) = match &turn.decision.route {
        Route::Agent { model, level } => (Some(model.model.as_str()), Some(&model.provider), level.name.as_deref(), level.unknown.as_deref()),
        Route::Local { .. } => (None, None, None, None),
    };
    json!(TurnResult { outcome, difficulty: turn.decision.difficulty, reason: turn.decision.reason, model, provider, reasoning, unknown_level, fallback, replies, expects_reply, informed, guidance_left_out, usage, history_marks: &turn.marks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_names_left_out_guidance_only_when_there_is_some() {
        let decision = Decision { route: Route::Local { offline: false }, difficulty: router::Difficulty::Normal, reason: "ai" };
        let turn = Turn { lang: "de".into(), mode: Mode::OnlyAi, decision, step: StepId::default(), marks: Vec::new() };
        let result = |left_out: &[String]| {
            let answer = Outcome::Answer { text: "Ja.".into(), done: Vec::new(), truncated: false };
            finish(&answer, &turn, Vec::new(), false, left_out, &Spent::default())
        };
        assert!(result(&[]).get("guidance_left_out").is_none());
        assert_eq!(result(&["weather".into()])["guidance_left_out"], json!(["weather"]));
    }
}
