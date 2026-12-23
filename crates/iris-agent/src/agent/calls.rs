//! The calls of one reply: each is checked, refused, carried out or held for the user's yes, and gets exactly one result.

use super::{Done, Executor, Outcome, Session};
use crate::days;
use crate::provider::{Message, ToolCall};
use crate::select;
use iris_core::actions::{registry, Checked, Rejection};
use iris_core::tool::Risk;
use serde_json::{json, Map, Value};

/// What becomes of one call of the model.
enum Step {
    /// Not carried out; the model gets this result.
    Refuse(Value),
    Load,
    /// Looks something up on the host: may run together with the lookups next to it.
    Read(Checked),
    Run(Checked),
    /// Waits for the user's yes. `found`: the question says something the model did not write, such as the real name of a
    /// sender.
    Confirm { checked: Checked, risk: Risk, found: bool },
}

/// Answers the queued calls in their order, each with exactly one result. Lookups that follow each other directly are
/// one group; every other call is a border that nothing crosses, so what stands before an action is finished before it
/// runs. An error or a no concerns only its own call. Stops at a call that needs the user's yes: the calls behind it
/// stay queued. With the question comes whether it, or what was carried out before it, may hold words of others.
pub(super) fn answer_calls(s: &mut Session, executor: &dyn Executor) -> Option<(Outcome, bool)> {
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
            Step::Confirm { checked, risk, found } => {
                let outcome = Outcome::Confirm { id: checked.id.clone(), args: checked.shown(), risk, done: s.done.clone() };
                s.waiting = Some((call, checked));
                return Some((outcome, found || s.results));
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
    if after_results || tool.is_some_and(|t| t.confirm) || executor.asks_first(&checked) {
        let written = checked.shown();
        return match executor.resolve(checked) {
            Ok(checked) => Step::Confirm { found: checked.shown() != written, checked, risk },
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

pub(super) fn run(s: &mut Session, call: &ToolCall, checked: Checked, executor: &dyn Executor) {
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
    let action = registry().get(&checked.id);
    // what an action keeps for later requests is the user's or was confirmed, and it returns nothing of others
    // (modules/README.md): "remember this too" needs no question
    s.results |= !action.is_some_and(|a| a.confirm_after_results);
    let risk = action.map_or(Risk::Act, |a| a.risk);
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
pub(super) fn tell(s: &mut Session, call: &ToolCall, result: &Value) {
    let content = days::named(result, s.now.date()).to_string();
    s.messages.push(Message::Tool { tool_call_id: call.id.clone(), content });
}
