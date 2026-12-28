//! The workspace as the engine sees it: steps to begin, to end and to take back ([`StepStore`]). What comes out is for a
//! language model, so it names things by kind and title and not by table and id.

use crate::workspace::{DraftFault, Error, LostTag, Named, Origin, Problem, Result, Reverted, State, Step, Table, TakenBack, Workspace};
use iris_core::steps::{self, Refused, StepStore};
use serde_json::{json, Value};

/// How many rows a result names.
const NAMED_MAX: usize = 10;
/// How much of each title.
const TITLE_CHARS: usize = 80;

/// What a row is called outside of the store.
pub fn kind(table: Table) -> &'static str {
    match table {
        Table::Task => "list_item",
        other => other.name(),
    }
}

/// Runs `write` once more when another connection kept the file locked. That one has had its time then, and nothing was
/// changed. After the second time the caller says so instead of losing the change silently.
pub fn persistent<T, E>(mut write: impl FnMut() -> std::result::Result<T, E>, busy: impl Fn(&E) -> bool) -> std::result::Result<T, E> {
    match write() {
        Err(e) if busy(&e) => write(),
        result => result,
    }
}

fn twice<T>(write: impl FnMut() -> Result<T>) -> std::result::Result<T, Refused> {
    persistent(write, |e| matches!(e, Error::Busy)).map_err(refused)
}

/// `{kind, title, was}` for each row.
pub fn undone(changes: &[Reverted]) -> Vec<Value> {
    changes.iter().map(|Reverted { row: Named { table, name, .. }, was }| json!({"kind": kind(*table), "title": cut(name), "was": was.code()})).collect()
}

/// `{kind, title, tag}` for each; a tag itself has only its name.
pub fn lost(tags: &[LostTag]) -> Vec<Value> {
    let fact = |tag: &LostTag| match tag.table {
        Table::Tag => json!({"kind": "tag", "title": cut(&tag.tag)}),
        table => json!({"kind": kind(table), "title": cut(&tag.name), "tag": cut(&tag.tag)}),
    };
    tags.iter().map(fact).collect()
}

/// The code of a failed undo, and the rows that stand in the way.
pub fn refused(error: Error) -> Refused {
    let code = match &error {
        Error::Busy => "busy",
        Error::NoStep(_) | Error::Undone(_) => "gone",
        Error::Imported(_) => "imported",
        Error::StepClosed(_) => "step_closed",
        Error::Draft(_) => "draft_open",
        Error::Refused(_) => "changed_since",
        _ => "failed",
    };
    let Error::Refused(problems) = error else { return Refused::new(code) };
    Refused { code, data: rows(&problems, problems.len()) }
}

/// The same for what a draft refuses, with the code of the fault.
pub fn refused_draft(fault: &DraftFault) -> Refused {
    let data = match fault {
        DraftFault::Failed(problems) => rows(problems, problems.len()),
        DraftFault::Conflicts { rows: problems, total } => rows(problems, *total),
        _ => Value::Null,
    };
    Refused { code: fault.code(), data }
}

/// `total`: how many there are, also when not all of them are among `problems`.
fn rows(problems: &[Problem], total: usize) -> Value {
    let row = |p: &Problem| json!({"kind": kind(p.table), "title": cut(&p.name), "reason": p.reason.code()});
    let named: Vec<Value> = problems.iter().take(NAMED_MAX).map(row).collect();
    let more = total.saturating_sub(named.len());
    let mut data = json!({"rows": named});
    if more > 0 {
        data["more"] = json!(more);
    }
    data
}

fn cut(name: &str) -> String {
    name.chars().take(TITLE_CHARS).collect()
}

impl StepStore for Workspace {
    fn begin_step(&self) -> std::result::Result<String, Refused> {
        twice(|| Workspace::begin_step(self, Origin::Agent, None, ""))
    }

    fn is_open(&self, step: &str) -> bool {
        match self.step(step) {
            Ok(step) => step.state == State::Open,
            // what else is wrong the next write says itself
            Err(e) => !matches!(e, Error::NoStep(_)),
        }
    }

    fn has_changed(&self, step: &str) -> bool {
        self.step_has_changed(step).unwrap_or(true)
    }

    fn set_outside(&self, step: &str, outside: &Value) -> std::result::Result<(), Refused> {
        twice(|| self.set_effects(step, outside))
    }

    fn end_step(&self, step: &str) -> std::result::Result<(), Refused> {
        twice(|| Workspace::end_step(self, step).map(drop))
    }

    fn latest_step(&self, since_ms: i64, own: Option<&str>) -> Option<String> {
        Workspace::latest_step(self, Origin::Agent, since_ms, own).ok().flatten().map(|step| step.id)
    }

    fn only_outside(&self, step: &str) -> Option<Value> {
        let effects = self.step(step).ok()?.effects;
        (!effects.is_null() && !self.has_changed(step)).then_some(effects)
    }

    fn undo(&self, step: &str) -> std::result::Result<steps::TakenBack, Refused> {
        let TakenBack { step: Step { effects, .. }, changes, lost: tags, .. } = twice(|| Workspace::undo(self, step))?;
        Ok(steps::TakenBack { undone: undone(&changes), lost: lost(&tags), outside: effects })
    }
}
