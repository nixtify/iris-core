//! The calls of one reply: each is checked, refused, carried out or held for the user's yes, and gets exactly one result.

use super::desk::{Asking, Desk, Verdict};
use super::draft::building;
use super::room::LOAD_MORE;
use super::{Done, Executor, Prepared, Session};
use crate::confirm::words::{Decide, Decision, DECIDE};
use crate::days;
use crate::events::STOPPED;
use crate::inbox::{self, End};
use crate::provider::{Message, ToolCall};
use crate::say::{self, SAY};
use crate::select;
use iris_core::actions::{registry, Checked, Rejection};
use iris_core::tool::Risk;
use serde_json::{json, Map, Value};

/// The engine's own action that takes back the request before.
const UNDO: &str = "entry.undo";

/// What becomes of one call of the model.
enum Step {
    /// Not carried out; the model gets this result.
    Refuse(Value),
    /// Not carried out, because the user has said something since the model called it.
    Interrupted,
    Load,
    /// A sentence for the user.
    Say(String),
    /// The next part of a result that was cut.
    LoadMore,
    /// Looks something up on the host: may run together with the lookups next to it.
    Read(Checked),
    Run(Checked),
    /// Waits for the user's yes.
    Confirm(Box<Asking>),
    /// Says what the user's message means for an open confirmation.
    Decide(Decide),
}

/// Where the turn stops for the user.
pub(super) enum Pause {
    /// `call` needs a yes nobody was asked for yet.
    New { call: ToolCall, asking: Box<Asking> },
    /// The user's words were no valid yes to `id`: the same question once more.
    Again { call: ToolCall, id: String, needs_named: bool },
}

/// Answers the queued calls in their order, each with exactly one result. Lookups that follow each other directly are
/// one group; every other call is a border that nothing crosses, so what stands before an action is finished before it
/// runs. An error or a no concerns only its own call. Stops at a call that needs the user's yes: the calls behind it
/// stay queued.
///
/// What the user says meanwhile counts at once: after a stop no call begins any more, and after a sentence only lookups
/// do. The model hears of the others and calls them again if the user still wants them.
pub(super) fn answer_calls(s: &mut Session, desk: &Desk, executor: &dyn Executor) -> Option<Pause> {
    let mut reads = Vec::new();
    while let Some(call) = s.queue.pop_front() {
        // the lookups before it end first: the user may speak or stop meanwhile, and that decides about this call too
        if !looks_up(s, &call) {
            run_reads(s, std::mem::take(&mut reads), executor);
        }
        let step = step(s, &call, executor);
        if !matches!(step, Step::Read(_)) {
            run_reads(s, std::mem::take(&mut reads), executor);
        }
        match step {
            Step::Read(checked) => reads.push((call, checked)),
            Step::Refuse(result) => tell(s, &call, &result),
            Step::Interrupted => interrupted(s, &call),
            Step::Load => {
                let result = load(s, &call.function.arguments);
                tell(s, &call, &result);
            }
            Step::Say(text) => {
                // some models write it beside their calls and say it once more
                if !s.interims.contains(&text) {
                    s.events.say(&text);
                    s.interims.push(text);
                }
                tell(s, &call, &json!({"ok": true}));
            }
            Step::LoadMore => {
                // what other people wrote can be in the rest as much as in the beginning
                s.results = true;
                s.read = true;
                let content = s.room.more(&call.function.arguments, s.now.date());
                answered(s, &call, content);
            }
            Step::Run(checked) => run(s, &call, checked, executor),
            // the question ends the turn, unless the user has said something that the model must read first
            Step::Confirm(asking) => match s.inbox.close() {
                End::Now => return Some(Pause::New { call, asking }),
                End::Spoken => interrupted(s, &call),
                End::Stopped => tell(s, &call, &stopped()),
            },
            Step::Decide(decide) => {
                if let Some(needs_named) = carry_out_decision(s, &call, &decide, desk, executor) {
                    match s.inbox.close() {
                        End::Now => return Some(Pause::Again { call, id: decide.id, needs_named }),
                        End::Spoken => {
                            s.undecided = true;
                            interrupted(s, &call);
                        }
                        End::Stopped => tell(s, &call, &stopped()),
                    }
                }
            }
        }
    }
    run_reads(s, reads, executor);
    None
}

/// Whether `call` names a lookup of the host, which may run together with those before it.
fn looks_up(s: &Session, call: &ToolCall) -> bool {
    let tool = s.all.iter().find(|tool| tool.name == call.function.name);
    tool.is_some_and(|tool| tool.risk == Risk::Read && registry().get(&tool.id).is_some_and(|action| action.exec == "host"))
}

/// Checks the next call and decides what becomes of it. Nothing is carried out here.
fn step(s: &mut Session, call: &ToolCall, executor: &dyn Executor) -> Step {
    if s.inbox.stopped() {
        return Step::Refuse(stopped());
    }
    if s.left == 0 {
        return Step::Refuse(json!({"ok": false, "error": "too_many_calls"}));
    }
    // has a limit of its own, so that talking takes nothing from the work
    if call.function.name == SAY {
        if s.inbox.spoken() {
            return Step::Interrupted;
        }
        return sentence(s, &call.function.arguments);
    }
    s.left -= 1;
    if call.function.name == select::LOAD {
        return Step::Load;
    }
    if call.function.name == LOAD_MORE {
        return Step::LoadMore;
    }
    if call.function.name == DECIDE {
        if s.inbox.spoken() {
            s.undecided = s.may_decide && s.rounds == 1;
            return Step::Interrupted;
        }
        return decision(s, &call.function.arguments, executor);
    }
    if s.veil.as_ref().is_some_and(|v| v.unresolved(&call.function.arguments)) {
        return Step::Refuse(json!({"ok": false, "error": "unknown_placeholder"}));
    }
    let checked = match registry().check_call(&call.function.name, &call.function.arguments, &s.allowed, &s.now) {
        Ok(checked) => checked,
        Err(rejection) => return Step::Refuse(refusal(&rejection)),
    };
    let tool = s.all.iter().find(|t| t.id == checked.id);
    let risk = tool.map_or(Risk::Act, |t| t.risk);
    let action = registry().get(&checked.id);
    let after_results = s.informed && action.is_some_and(|a| a.confirm_after_results);
    if risk != Risk::Read && s.inbox.spoken() {
        return Step::Interrupted;
    }
    // it would take back from the notes what the draft was built on
    if checked.id == UNDO && building(executor) {
        return Step::Refuse(json!({"ok": false, "error": "draft_open"}));
    }
    let written = checked.shown();
    // the question about the whole draft takes the place of one about each change in it
    let previewed = action.is_some_and(|a| a.preview) && executor.drafts().is_some();
    let checked = match executor.prepare(checked, !previewed && (after_results || tool.is_some_and(|t| t.confirm))) {
        Ok(Prepared { ask: true, .. }) if building(executor) => return Step::Refuse(json!({"ok": false, "error": "draft_confirming"})),
        Ok(Prepared { action, ask: true, consent }) => {
            return Step::Confirm(Box::new(Asking { found: action.shown() != written, checked: action, risk, consent }));
        }
        Ok(prepared) => prepared.action,
        Err(result) => {
            // it can offer choices that quote other people, such as the beginning of a notification
            s.results = true;
            s.read = true;
            return Step::Refuse(result);
        }
    };
    if action.is_some_and(|a| a.exec == "host") && risk == Risk::Read {
        Step::Read(checked)
    } else if s.inbox.stopped() {
        // the phone may have looked for a while what the action is about
        Step::Refuse(stopped())
    } else if risk != Risk::Read && s.inbox.spoken() {
        Step::Interrupted
    } else {
        Step::Run(checked)
    }
}

/// A sentence for the user, unless there were enough of them.
fn sentence(s: &Session, arguments: &str) -> Step {
    if s.veil.as_ref().is_some_and(|v| v.unresolved(arguments)) {
        return Step::Refuse(json!({"ok": false, "error": "unknown_placeholder"}));
    }
    match say::sentence(arguments) {
        Ok(text) if s.interims.len() >= say::MAX_INTERIMS && !s.interims.contains(&text) => Step::Refuse(json!({"ok": false, "error": "too_many"})),
        Ok(text) => Step::Say(text),
        Err(error) => Step::Refuse(json!({"ok": false, "error": error})),
    }
}

/// A decision about an open confirmation counts only in the first reply to the user's message. Later the model has read
/// results, and whatever they say, only the user can agree.
fn decision(s: &Session, arguments: &str, executor: &dyn Executor) -> Step {
    if s.rounds != 1 || !s.may_decide {
        return Step::Refuse(json!({"ok": false, "error": "too_late"}));
    }
    if building(executor) {
        return Step::Refuse(json!({"ok": false, "error": "draft_confirming"}));
    }
    match serde_json::from_str(arguments) {
        Ok(decide) => Step::Decide(decide),
        Err(_) => Step::Refuse(json!({"ok": false, "error": "malformed"})),
    }
}

/// Does what the model decided, as far as the core agrees. `Some`: it was no valid yes, and the user is asked again;
/// the value says whether for want of a word that names the action.
fn carry_out_decision(s: &mut Session, call: &ToolCall, decide: &Decide, desk: &Desk, executor: &dyn Executor) -> Option<bool> {
    match desk.decide(decide, &s.said, &s.lang, s.imported) {
        Verdict::Run(open) => {
            let result = s.events.step(&open.checked.id, || open.execute(executor));
            let told = open.decided(Some(&result));
            let risk = open.draft_risk();
            decided_call(s, call, open.checked, risk, result, &told);
        }
        Verdict::Closed(open) => {
            s.inbox.answered();
            let result = match (open.draft(), executor.drafts()) {
                (Some(draft), Some(drafts)) if decide.decision == Decision::Change => {
                    // what the turn has done until here is beside the draft it goes back into
                    s.done.iter_mut().for_each(|done| done.for_good = true);
                    Some(drafts.resume(draft))
                }
                (Some(draft), Some(drafts)) => Some(drafts.reject(draft)),
                _ => None,
            };
            let told = open.decided(result.as_ref());
            tell(s, call, &told);
        }
        Verdict::Refused(refused) => tell(s, call, &json!({"ok": false, "error": refused.to_string()})),
        Verdict::Ask { needs_named } => return Some(needs_named),
    }
    None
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
    let result = s.events.step(&checked.id, || executor.execute(&checked, None));
    finished(s, call, checked, result, None);
}

/// Carries out a group of lookups. Their results are kept in the order of the calls, whichever finished first.
fn run_reads(s: &mut Session, reads: Vec<(ToolCall, Checked)>, executor: &dyn Executor) {
    if reads.is_empty() {
        return;
    }
    if s.inbox.stopped() {
        return reads.iter().for_each(|(call, _)| tell(s, call, &stopped()));
    }
    let (calls, actions): (Vec<ToolCall>, Vec<Checked>) = reads.into_iter().unzip();
    // every call gets a result, whatever the executor returns
    let results = executor.execute_reads(&actions, &s.events).into_iter().chain(std::iter::repeat_with(|| json!({"ok": false, "error": "failed"})));
    for ((call, checked), result) in calls.iter().zip(actions).zip(results) {
        finished(s, call, checked, result, None);
    }
}

/// `checked` was carried out after the user's yes. `risk`: that of the question, where it says more than the action's
/// own. The yes to a draft settles what was done until then as well.
pub(super) fn decided_call(s: &mut Session, call: &ToolCall, checked: Checked, risk: Option<Risk>, result: Value, told: &Value) {
    finished(s, call, checked, result, Some(told));
    let Some(risk) = risk else { return };
    s.done.iter_mut().for_each(|done| done.for_good = true);
    if let Some(done) = s.done.last_mut() {
        done.risk = risk;
    }
    s.inbox.answered();
}

/// `checked` was carried out with `result`. The model reads that, or what `told` makes of it.
fn finished(s: &mut Session, call: &ToolCall, checked: Checked, result: Value, told: Option<&Value>) {
    tell(s, call, told.unwrap_or(&result));
    let action = registry().get(&checked.id);
    // what an action keeps for later requests is the user's or was confirmed, and it returns nothing of others
    // (modules/README.md): "remember this too" needs no question
    let others = !action.is_some_and(|a| a.confirm_after_results);
    s.results |= others;
    s.read |= others;
    let risk = action.map_or(Risk::Act, |a| a.risk);
    let done = Done { id: checked.id, risk, args: checked.args, result, for_good: false };
    // what the user said before this request has had its effect: it is not to be sent again. A change in a draft has none
    // yet
    if done.changed() && done.result["preview"] != true {
        s.inbox.answered();
    }
    s.done.push(done);
}

/// What the model reads about a call that was still to come when the user stopped the turn.
fn stopped() -> Value {
    json!({"ok": false, "error": STOPPED})
}

/// Tells the model that `call` was not carried out because the user has said something. What that means is said once.
fn interrupted(s: &mut Session, call: &ToolCall) {
    let mut result = json!({"ok": false, "error": "interrupted"});
    if !std::mem::replace(&mut s.explained, true) {
        result["hint"] = json!(inbox::words(&s.lang).interrupted);
    }
    tell(s, call, &result);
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

/// Answers a call: the model reads `result` with the days beside its dates ([`days::named`]) and cut to the room there
/// is ([`super::room`]). Every result passes here, so none goes without either; what the app gets ([`Done`]) stays as it
/// was. Only what `load_module` brings is no data: the modules' guidance has a limit of its own and stays whole.
pub(super) fn tell(s: &mut Session, call: &ToolCall, result: &Value) {
    let named = days::named(result, s.now.date());
    let content = if call.function.name == select::LOAD { named.to_string() } else { s.room.show(&call.function.name, &named) };
    answered(s, call, content);
}

fn answered(s: &mut Session, call: &ToolCall, content: String) {
    s.messages.push(Message::Tool { tool_call_id: call.id.clone(), content });
}
