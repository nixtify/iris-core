//! The tool loop: model, checked tool calls, confirmation, results, until the model answers in text.

use crate::confirm::words as confirming;
use crate::confirm::{Question, Refused};
use crate::conversation;
use crate::events::{Events, Said};
use crate::guidance;
use crate::history::{self, Earlier};
use crate::inbox::{End, Inbox};
use crate::model::ModelRef;
use crate::persona::{self, Character};
use crate::prompt;
use crate::say;
use crate::select;
use crate::provider::{Message, Options, ToolCall, MAX_TOOL_CALLS};
use crate::tokens;
use crate::usage::{Fixed, Spent};
use crate::veil::{Privacy, Veil};
use crate::Error;
use iris_cloud::Transport;
use iris_core::actions::{registry, Action, Checked};
use iris_core::tool::{self, Risk, Tool};
use jiff::Zoned;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::sync::Arc;

mod calls;
mod desk;
mod draft;
pub(crate) mod room;
mod spoken;

use calls::{answer_calls, decided_call, tell, Pause};
pub use desk::{Asked, Begun, Closed, Desk};
pub use draft::{DraftRef, Drafts, Proposed, DRAFT};
use desk::{Open, Paused};
use draft::{building, Building};
use room::Room;

/// Most model calls after what the user said last. A model that keeps calling tools without answering ends the turn.
pub const MAX_ROUNDS: usize = 6;
/// Most model calls in one turn, however often the user says something in it.
pub const MAX_ROUNDS_IN_ALL: usize = 18;

/// An action as it is before the model's call becomes real.
#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    /// With the real names in its arguments and what else tells its target from others, when it was looked up.
    pub action: Checked,
    /// The user must say yes first.
    pub ask: bool,
    /// The online service that yes is also for. The question names it.
    pub consent: Option<String>,
}

/// Carries out a checked action and tells the model what came of it.
pub trait Executor {
    /// The host's clock, in milliseconds since 1970. How long a confirmation counts is measured with it.
    fn now_ms(&self) -> i64;

    /// `{"ok": true, ...}` with what the model needs to know (a reply text, data that was read), or
    /// `{"ok": false, "error": "<code>"}`. `consent`: the online service the user agreed to with this very action
    /// ([`Prepared::consent`]); `None` when nobody was asked.
    fn execute(&self, action: &Checked, consent: Option<&str>) -> Value;

    /// [`Executor::execute`] for the action of the confirmation `id`, once the user has said yes: a tick, or words in a
    /// later turn. A host that takes changes back by request needs to know which request asked.
    fn execute_confirmed(&self, id: &str, action: &Checked, consent: Option<&str>) -> Value {
        let _ = id;
        self.execute(action, consent)
    }

    /// Carries out calls that only look something up on the host and wait for nobody: one result per action, in the
    /// order of `actions`. A host whose lookups may overlap can carry them out at the same time; by default they run
    /// one after the other. Each is carried out within [`Events::step`], so that the user sees it when it really runs.
    fn execute_reads(&self, actions: &[Checked], events: &Events) -> Vec<Value> {
        actions.iter().map(|a| events.step(&a.id, || self.execute(a, None))).collect()
    }

    /// Before anything happens, and without changing anything: whether the user must be asked, and about what. `ask`:
    /// the tool's own confirmation already asks for a yes; the executor can only add one (a favorite the user marked
    /// "ask first"), never take one away. When the user will be asked, what the action is about is looked up: the
    /// question then names the real thing, and `execute` acts on it alone. The error is the result the model reads;
    /// the user is not asked. By default the action stays as the model made it.
    fn prepare(&self, action: Checked, ask: bool) -> Result<Prepared, Value> {
        Ok(Prepared { action, ask, consent: None })
    }

    /// The drafts for larger changes, when the host shows them to the user. An action with
    /// [`Action::preview`] then asks for no yes of its own.
    fn drafts(&self) -> Option<&dyn Drafts> {
        None
    }
}

/// One request of the user.
pub struct Request<'a> {
    /// What [`Desk::begin`] gave for this request; its time is the turn's clock.
    pub begun: Begun,
    pub lang: &'a str,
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
    /// The names the model must not read ([`crate::veil`]). `None`: it reads everything as it is.
    pub privacy: Option<&'a Privacy>,
    /// The user speaks and the answer is read aloud ([`crate::conversation`]).
    pub spoken: bool,
}

/// An action that was carried out in this turn.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Done {
    pub id: String,
    /// The action's own risk: whether it only looked something up or changed something.
    pub risk: Risk,
    pub args: Map<String, Value>,
    pub result: Value,
    /// Carried out before the turn took up a draft again, or by the yes to one: no draft holds it any more.
    #[serde(skip)]
    pub(crate) for_good: bool,
}

/// How a turn ended, or where it waits.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    /// The model answered in text. `done`: the actions carried out on the way.
    Answer { text: String, done: Vec<Done>, truncated: bool },
    /// The model wants an action the user must confirm first. The question stays on the [`Desk`] until it is answered:
    /// by a tick ([`Agent::confirm`]) or by what the user says next ([`Agent::start`]).
    Confirm {
        #[serde(flatten)]
        question: Question,
        done: Vec<Done>,
    },
    /// The user has decided about a draft on the screen, and no turn waited for that. `done` has what came of it.
    Decided { done: Vec<Done> },
    /// The user stopped the turn ([`Inbox::stop`]). Nothing is taken back. `text`: what the model says about how far it got;
    /// `None` when nothing was changed, when that failed, or when the user stopped once more.
    Stopped {
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        done: Vec<Done>,
    },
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
    events: Events,
    /// What the user says meanwhile.
    inbox: Inbox,
    /// The sentences before the answer so far ([`say::MAX_INTERIMS`]).
    interims: Vec<String>,
    now: Zoned,
    messages: Vec<Message>,
    /// Calls of the model's last reply that are not answered yet.
    queue: VecDeque<ToolCall>,
    /// How many calls of that reply may still be carried out ([`MAX_TOOL_CALLS`] at first).
    left: usize,
    /// What the user said last: a decision about an open confirmation is judged by it.
    said: String,
    /// The model had decided by these words, but the user said more before that counted.
    undecided: bool,
    /// A call of the model's last reply has brought back something to read.
    read: bool,
    /// The model has read what `interrupted` means.
    explained: bool,
    /// Open confirmations were shown to the model: its first reply to words of the user may decide about them.
    may_decide: bool,
    /// Model calls since the user said something last, and in the whole turn.
    rounds: usize,
    in_all: usize,
    /// How large the parts of every request are.
    fixed: Fixed,
    done: Vec<Done>,
    /// What the results may still take up, and what of them was cut off.
    room: Room,
    /// Something an action returned or a lookup found is among the messages, or an earlier answer that may repeat such a
    /// thing, or the user imported the character. It may hold words of other people.
    results: bool,
    /// [`Session::results`] when the model was last asked: whether it knew such words when it made the queued calls.
    informed: bool,
    /// The user imported the character: a yes in words must name the action, whatever its risk ([`Desk::decide`]).
    imported: bool,
    /// Offered modules whose guidance had no room.
    left_out: Vec<String>,
    veil: Option<Veil>,
}

/// Runs the turns of a conversation, one at a time. What waits for the user is on the [`Desk`].
pub struct Agent {
    transport: Arc<dyn Transport>,
    desk: Arc<Desk>,
    guidance: guidance::Source,
    left_out: Vec<String>,
    informed: bool,
    spent: Spent,
    character: Character,
    events: Events,
    inbox: Inbox,
}

impl Agent {
    pub fn new(transport: Arc<dyn Transport>, desk: Arc<Desk>) -> Self {
        Self { transport, desk, guidance: guidance::of, left_out: Vec::new(), informed: true, spent: Spent::default(), character: Character::new(persona::standard()), events: Events::default(), inbox: Inbox::default() }
    }

    /// Who speaks from the next turn on; the standard pack with its dials on their defaults without this. A turn that
    /// waits for a confirmation goes on as the character it began with.
    pub fn speak_as(&mut self, character: Character) {
        self.character = character;
    }

    /// Who hears what happens in the turns from now on, also in one that goes on after a confirmation. With a listener the
    /// model's replies are streamed; without one they come whole.
    pub fn report_to(&mut self, events: Events) {
        self.events = events;
    }

    /// Where the turns from now on look for what the user says while they run.
    pub fn listen_to(&mut self, inbox: Inbox) {
        self.inbox = inbox;
    }

    /// Starts a turn. Open confirmations stay open: the model is told about them and says in its first reply whether
    /// the user's words answer one ([`crate::confirm::words::DECIDE`]).
    pub fn start(&mut self, request: Request, executor: &dyn Executor) -> Outcome {
        self.left_out.clear();
        self.informed = true;
        self.spent = Spent::default();
        let Some(now) = prompt::clock(request.begun.at, request.zone) else {
            return failed(Error::Protocol, Vec::new());
        };
        let all = tool::tools(request.actions, request.lang);
        let offered = select::offered(request.actions, request.likely);
        let tools = tool::tools(&offered, request.lang);
        let loadable = select::loadable(request.actions, &tools);
        // a call of an available tool that was not sent is checked like any other: it could have been sent
        let allowed = all.iter().map(|t| t.id.clone()).collect();
        let guidance = guidance::offered_from(self.guidance, &offered, request.likely);
        let (mut open, quoted) = self.desk.for_model(now.date());
        let mut veil = request.privacy.map(|p| Veil::new(p, request.lang));
        let memory = veil.as_mut().map(|v| v.hide(request.memory));
        let mut system = prompt::system_as(&self.character, request.lang, &now, executor.drafts().is_some(), &guidance.text, memory.as_deref().unwrap_or(request.memory));
        if request.spoken {
            system.push_str("\n\n");
            system.push_str(conversation::rules(request.lang));
        }
        if let Some(veil) = &mut veil {
            system.push_str("\n\n");
            system.push_str(veil.rule());
            open.iter_mut().for_each(|question| veil.hide_values(question));
        }
        if !open.is_empty() {
            system.push_str("\n\n");
            system.push_str(&confirming::instruction(&open, request.lang));
        }
        let mut messages = vec![Message::System { content: system }];
        let (earlier, informed) = history::sent(&history::as_heard(request.history, request.lang));
        let fixed = Fixed {
            character: tokens::estimate(&prompt::opening(&self.character, request.lang)),
            guidance: tokens::estimate(&guidance.text),
            memory: tokens::estimate(prompt::kept(memory.as_deref().unwrap_or(request.memory))),
            earlier: earlier.len(),
        };
        messages.extend(earlier);
        messages.push(Message::User { content: request.text.to_string() });
        // a character somebody else wrote is their words too
        let imported = self.character.persona().imported();
        let informed = informed || quoted || imported;
        let session = Session {
            model: request.model.clone(),
            options: request.options,
            lang: request.lang.to_string(),
            tools,
            all,
            loadable,
            allowed,
            guidance: self.guidance,
            events: self.events.clone(),
            inbox: self.inbox.clone(),
            interims: Vec::new(),
            now,
            messages,
            queue: VecDeque::new(),
            left: 0,
            said: request.text.to_string(),
            undecided: false,
            read: false,
            explained: false,
            may_decide: !open.is_empty(),
            rounds: 0,
            in_all: 0,
            fixed,
            done: Vec::new(),
            room: Room::default(),
            results: informed,
            informed,
            imported,
            left_out: guidance.left_out,
            veil,
        };
        self.inbox.open(request.lang);
        self.drive(session, executor)
    }

    /// The offered modules of the last turn whose guidance had no room in the instruction
    /// ([`guidance::MAX_OFFERED_TOKENS`]): their ids, for the log.
    pub fn guidance_left_out(&self) -> &[String] {
        &self.left_out
    }

    /// Whether the model's last reply may repeat words of others: it had read a result in this turn, or the turn speaks as
    /// an imported character or began with an answer of which that is true. For [`Outcome::Confirm`]: whether the question
    /// may, which names what was looked up although the model has not read it. The host keeps it with the answer and gives
    /// it back ([`Earlier::informed`]).
    pub fn informed(&self) -> bool {
        self.informed
    }

    /// What the turn asked the model since its last result, and what the provider says about it.
    pub fn spent(&self) -> &Spent {
        &self.spent
    }

    /// The user's direct answer to the confirmation `id`: [`Desk::tick`] and [`Agent::carry_out`], or [`Desk::close`]
    /// and [`Agent::decline`].
    pub fn confirm(&mut self, id: &str, yes: bool, executor: &dyn Executor) -> Result<Outcome, Refused> {
        if yes {
            self.desk.tick(id, executor.now_ms())?;
            return self.carry_out(id, executor);
        }
        let closed = self.desk.close(id)?;
        Ok(self.decline(closed, executor))
    }

    /// Carries out the action the user ticked, exactly as it was shown, and goes on with the turn that asked. When it is
    /// off the desk by now, nothing happens. Stopped before it began, the action is not carried out, and the question is
    /// open as before.
    pub fn carry_out(&mut self, id: &str, executor: &dyn Executor) -> Result<Outcome, Refused> {
        if self.inbox.stopped() {
            self.desk.untick(id)?;
            return Ok(Outcome::Stopped { text: None, done: Vec::new() });
        }
        let open = self.desk.take_ticked(id)?;
        if let Some(paused) = &open.paused {
            self.inbox.open(paused.session.lang.as_str());
        }
        let result = self.events.step(&open.checked.id, || open.execute(executor));
        let told = open.told(&result);
        let risk = open.draft_risk();
        let Open { checked, paused, .. } = *open;
        let Some(paused) = paused else { return Ok(self.decided(checked, risk, result)) };
        Ok(self.resume(paused, |s, call| decided_call(s, call, checked, risk, result, &told), executor))
    }

    /// Tells the model that the user does not want the action, and goes on with the turn that asked. What Iris says to that
    /// comes after a question she may have asked in the meantime.
    pub fn decline(&mut self, closed: Closed, executor: &dyn Executor) -> Outcome {
        self.desk.moves_on();
        if let Some(paused) = &closed.0.paused {
            self.inbox.open(paused.session.lang.as_str());
        }
        let result = match (closed.draft(), executor.drafts()) {
            (Some(draft), Some(drafts)) => drafts.reject(draft),
            _ => json!({"ok": false, "error": "declined"}),
        };
        let told = closed.0.told(&result);
        let risk = closed.0.draft_risk();
        let Open { checked, paused, .. } = *closed.0;
        let Some(paused) = paused else { return self.decided(checked, risk, result) };
        self.resume(paused, |s, call| tell(s, call, &told), executor)
    }

    /// What came of a decision that no turn waited for: no model is asked, so nothing was spent.
    fn decided(&mut self, checked: Checked, risk: Option<Risk>, result: Value) -> Outcome {
        self.spent = Spent::default();
        self.left_out.clear();
        let risk = risk.unwrap_or_else(|| registry().get(&checked.id).map_or(Risk::Act, |a| a.risk));
        Outcome::Decided { done: vec![Done { id: checked.id, risk, args: checked.args, result, for_good: true }] }
    }

    /// Goes on with a turn once `answer` has given its waiting call a result.
    fn resume(&mut self, paused: Paused, answer: impl FnOnce(&mut Session, &ToolCall), executor: &dyn Executor) -> Outcome {
        let Paused { mut session, call, stale } = paused;
        self.left_out.clone_from(&session.left_out);
        self.informed = session.informed;
        session.events = self.events.clone();
        session.inbox = self.inbox.clone();
        self.spent = Spent::default();
        answer(&mut session, &call);
        // the user's words have been answered: what the model makes of them now comes too late
        session.may_decide = false;
        if stale {
            while let Some(call) = session.queue.pop_front() {
                tell(&mut session, &call, &json!({"ok": false, "error": "not_run"}));
            }
        }
        self.drive(session, executor)
    }

    /// Every turn ends here, whichever way: with an answer, what it has built becomes a question.
    fn drive(&mut self, s: Session, executor: &dyn Executor) -> Outcome {
        let (lang, imported) = (s.lang.clone(), s.imported);
        let building = Building::new(executor);
        let outcome = self.rounds(s, executor);
        let drafting = draft::building(executor);
        match outcome {
            // the draft is given up with this, and what was only in it never happened
            Outcome::Failed { error, mut done } if drafting => {
                draft::forget(&mut done);
                Outcome::Failed { error, done }
            }
            Outcome::Answer { text, mut done, truncated } => match building.proposed(&lang, &done) {
                Ok(proposed) => {
                    if let Some(proposed) = proposed {
                        draft::mark(&mut done);
                        self.desk.propose(proposed, Asked { lang: &lang, imported, quotes: self.informed, last: true }, executor.now_ms());
                    }
                    Outcome::Answer { text, done, truncated }
                }
                Err(error) => {
                    draft::forget(&mut done);
                    Outcome::Failed { error, done }
                }
            },
            other => other,
        }
    }

    fn rounds(&mut self, mut s: Session, executor: &dyn Executor) -> Outcome {
        self.left_out.clone_from(&s.left_out);
        loop {
            match answer_calls(&mut s, &self.desk, executor) {
                Some(Pause::New { call, asking }) => {
                    s.inbox.answered();
                    let done = s.done.clone();
                    self.informed = s.results || asking.found;
                    let question = self.desk.open(*asking, s, call, executor.now_ms());
                    return Outcome::Confirm { question, done };
                }
                Some(Pause::Again { call, id, needs_named }) => {
                    s.inbox.answered();
                    let done = s.done.clone();
                    // a question that may hold words of others made this turn begin informed
                    self.informed = s.results;
                    match self.desk.ask_again(&id, needs_named, s, call) {
                        Ok(question) => return Outcome::Confirm { question, done },
                        Err((session, call, refused)) => {
                            s = *session;
                            s.inbox.open(&s.lang);
                            tell(&mut s, &call, &json!({"ok": false, "error": refused.to_string()}));
                            continue;
                        }
                    }
                }
                None => {}
            }
            if s.inbox.stopped() {
                return self.conclude(s, building(executor));
            }
            if s.in_all < MAX_ROUNDS_IN_ALL {
                self.hear(&mut s, executor);
            }
            if s.rounds >= MAX_ROUNDS || s.in_all >= MAX_ROUNDS_IN_ALL {
                return failed(Error::Steps, s.done);
            }
            s.rounds += 1;
            s.in_all += 1;
            s.informed = s.results;
            self.informed = s.informed;
            let mut sent = s.tools.clone();
            sent.extend(select::load_tool(&s.loadable, &s.lang));
            sent.extend(s.room.tool(&s.lang));
            sent.push(say::tool(&s.lang));
            if s.may_decide && s.rounds == 1 {
                sent.push(confirming::tool(&s.lang));
            }
            let reply = self.ask(&mut s, &sent, 1);
            if s.inbox.stopped() {
                s.events.close(None, Said::Dropped, false);
                return self.conclude(s, building(executor));
            }
            let reply = match reply {
                Ok(r) => r,
                Err(e) => {
                    s.events.close(None, Said::Dropped, false);
                    return failed(e, s.done);
                }
            };
            // an answer ends the turn, unless the user has said something more: then it was a sentence on the way
            let whole = reply.tool_calls.is_empty();
            if whole {
                s.inbox.answered();
            }
            let mut end = if whole { s.inbox.close() } else { End::Spoken };
            if end == End::Stopped {
                s.events.close(None, Said::Dropped, false);
                return self.conclude(s, building(executor));
            }
            // no round is left for what was said meanwhile: the answer stands, and the sentence goes back to the app
            if whole && end == End::Spoken && s.in_all >= MAX_ROUNDS_IN_ALL {
                s.inbox.shut();
                end = End::Now;
            }
            let said = if end == End::Now { Said::Answer } else { Said::Interim };
            if s.events.close(reply.text.as_deref(), said, whole) && said == Said::Interim {
                s.interims.extend(reply.text.clone());
            }
            s.messages.push(Message::Assistant { content: reply.text.clone(), tool_calls: reply.tool_calls.clone() });
            if end == End::Now {
                return match reply.text {
                    Some(text) => Outcome::Answer { text, done: s.done, truncated: reply.truncated },
                    None => failed(Error::Protocol, s.done),
                };
            }
            s.queue = reply.tool_calls.into();
            s.read = false;
            s.left = MAX_TOOL_CALLS;
        }
    }
}

fn failed(error: Error, done: Vec<Done>) -> Outcome {
    Outcome::Failed { error: error.to_string(), done }
}

#[cfg(test)]
mod tests;
