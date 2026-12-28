//! Carries out the checked calls of the model: the core's skills here, the phone's own actions through [`Phone::call`].
//! A skill that asks a question cannot be answered inside the turn: the question goes back to the model, which can ask
//! the user in its answer.

use super::drafts::Drafting;
use super::{reads, AgentSlot};
use crate::Phone;
use iris_agent::{DRAFT, Drafts, Events, Executor, Inbox, Prepared};
use iris_core::actions::{registry, Action, Checked};
use iris_core::tool::Risk;
use iris_core::{Engine, Reply, ReplyKind, StepId, Target};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::cell::{Cell, RefCell};
use std::sync::{Arc, Mutex};

pub(super) struct Run<'a> {
    pub engine: &'a Mutex<Engine>,
    pub phone: &'a Arc<dyn Phone>,
    /// What the user says meanwhile: a stop ends lookups.
    pub inbox: &'a Inbox,
    pub lang: &'a str,
    /// What "undo" takes back together: everything this turn changes. It is another one when the turn goes on with a draft.
    pub step: Cell<StepId>,
    /// Knows which turn asked for a confirmation.
    pub slot: &'a AgentSlot,
    /// What the core's skills said to what worked, with their cards.
    pub replies: RefCell<Vec<Reply>>,
    /// How many of them no draft of this turn can take back: they were said before it took one up again, or before a yes.
    pub settled: Cell<usize>,
    pub drafting: Drafting,
}

/// Hands one of the phone's own actions to it. An answer that is no JSON object: `failed`.
pub(super) fn call(phone: &dyn Phone, action: &Checked, consent: Option<&str>) -> Value {
    object(&phone.call(action.id.clone(), Value::Object(action.args.clone()).to_string(), consent.map(str::to_string)))
}

fn object(answer: &str) -> Value {
    serde_json::from_str::<Value>(answer).ok().filter(Value::is_object).unwrap_or_else(|| json!({"ok": false, "error": "failed"}))
}

/// Whether the phone has done what it was called for, or cannot tell: `failed` is no refusal, the action may have broken
/// off halfway. "Undo" must then not take something older.
fn may_have_acted(result: &Value) -> bool {
    result["ok"] != json!(false) || result["error"] == json!("failed")
}

/// The answer of [`Phone::prepare`] when there is something to do.
#[derive(Deserialize)]
struct PreparedJson {
    ask: bool,
    #[serde(default)]
    args: Map<String, Value>,
    #[serde(default)]
    facts: Map<String, Value>,
    #[serde(default)]
    consent: Option<String>,
}

/// Lets the phone look at one of its own actions before it happens. An answer that is no valid JSON counts as a
/// failure: nobody is asked and nothing is done, for it may have been a "must ask".
fn prepare(phone: &dyn Phone, def: &Action, mut action: Checked, ask: bool) -> Result<Prepared, Value> {
    let answer = object(&phone.prepare(action.id.clone(), Value::Object(action.args.clone()).to_string()));
    if answer["ok"] == false {
        return Err(answer);
    }
    let found: PreparedJson = serde_json::from_value(answer).map_err(|_| json!({"ok": false, "error": "failed"}))?;
    let consent = found.consent.filter(|service| !service.is_empty());
    let ask = ask || found.ask || consent.is_some();
    if ask {
        // the action is carried out with these arguments, so they are only ones it has
        let args: Map<String, Value> = found.args.into_iter().filter(|(name, v)| (v.is_string() || v.is_number() || v.is_boolean()) && def.args.iter().any(|a| a.name == *name)).collect();
        if !args.is_empty() || !found.facts.is_empty() {
            action.args.extend(args.clone());
            action.target = Some(Target { keys: Vec::new(), args, facts: found.facts });
        }
    }
    Ok(Prepared { action, ask, consent })
}

impl<'a> Run<'a> {
    pub fn new(engine: &'a Mutex<Engine>, phone: &'a Arc<dyn Phone>, inbox: &'a Inbox, lang: &'a str, step: StepId, slot: &'a AgentSlot) -> Self {
        let run = Self { engine, phone, inbox, lang, step: Cell::new(step), slot, replies: RefCell::default(), settled: Cell::default(), drafting: slot.drafting() };
        // half a draft of an earlier turn, which could not be given up then
        run.abandon();
        run
    }

    /// Carries out `action`; what it changes belongs to the step that `step` picks.
    fn carry_out(&self, action: &Checked, consent: Option<&str>, step: impl FnOnce(&Engine) -> StepId) -> Value {
        let Some(def) = registry().get(&action.id) else { return json!({"ok": false, "error": "unknown_tool"}) };
        if def.exec == "host" {
            let result = call(self.phone.as_ref(), action, consent);
            if def.risk != Risk::Read && may_have_acted(&result) {
                let mut engine = self.engine.lock().unwrap();
                let step = step(&engine);
                engine.did(step, &action.id, &action.args);
            }
            return result;
        }
        // the tool loop carries out an action that needs confirmation only after the user said yes: the skill does
        // not ask a second time
        let confirmed = def.confirm || def.risk.needs_confirmation();
        let reply = {
            let mut engine = self.engine.lock().unwrap();
            let step = step(&engine);
            let reply = engine.within(step, |engine| engine.execute_checked(action, self.lang, confirmed));
            if reply.kind == ReplyKind::Question {
                engine.cancel_question();
            }
            reply
        };
        let result = reply.tool_result();
        // to ask for the draft again changes nothing in it
        if reply.preview && action.id != DRAFT {
            self.drafting.changed();
        }
        // "There is no timer." is a finished sentence, but nothing was done. What is in a draft is not done either
        if result["ok"] == json!(true) && !reply.preview {
            self.replies.borrow_mut().push(reply);
        }
        result
    }
}

impl Executor for Run<'_> {
    fn now_ms(&self) -> i64 {
        self.phone.now_ms()
    }

    fn execute(&self, action: &Checked, consent: Option<&str>) -> Value {
        self.carry_out(action, consent, |_| self.step.get())
    }

    /// It belongs to what the request that asked has changed, also when the yes came in the words of a later turn.
    fn execute_confirmed(&self, id: &str, action: &Checked, consent: Option<&str>) -> Value {
        let asked = self.slot.turn_of(id);
        self.carry_out(action, consent, |engine| asked.map_or(self.step.get(), |turn| engine.go_on(turn.step, self.step.get())))
    }

    fn drafts(&self) -> Option<&dyn Drafts> {
        self.drafting.shown().then_some(self)
    }

    fn execute_reads(&self, actions: &[Checked], events: &Events) -> Vec<Value> {
        reads::together(self.phone, actions, events, self.inbox)
    }

    fn prepare(&self, action: Checked, ask: bool) -> Result<Prepared, Value> {
        match registry().get(&action.id) {
            Some(def) if def.exec == "host" => prepare(self.phone.as_ref(), def, action, ask),
            _ if ask => {
                let action = self.engine.lock().unwrap().resolve(action, self.lang).map_err(|reply| reply.tool_result())?;
                Ok(Prepared { action, ask, consent: None })
            }
            _ => Ok(Prepared { action, ask, consent: None }),
        }
    }
}
