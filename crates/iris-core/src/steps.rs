//! Data of the core that keeps its own record of what each request changed: the workspace of `iris-store`, which depends
//! on this crate and not the other way round. The engine only says when a request begins, ends and is taken back, so that
//! one "undo" covers the notes, the timers and the settings of the phone alike.

use serde_json::Value;

/// Whether what a call changes in the workspace is first shown to the user. It then goes into a draft, which only counts
/// when they agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preview {
    /// Nobody would show it: the change is made, whatever it is.
    Never,
    /// When it is more than a small one, which is for the store to say.
    WhenLarge,
    Always,
}

/// The ids are those of the store.
pub trait StepStore: Send + Sync {
    /// Begins a step of the agent.
    fn begin_step(&self) -> Result<String, Refused>;

    /// Whether the step still takes changes. Not when it has ended, or when the person has taken it back on the screen.
    fn is_open(&self, step: &str) -> bool;

    /// Whether the step has changed anything so far.
    fn has_changed(&self, step: &str) -> bool;

    /// Keeps what the same request did elsewhere, for whoever is asked to take it back when the engine has forgotten that;
    /// `Null` for nothing. A step that did nothing else is kept for it.
    fn set_outside(&self, step: &str, outside: &Value) -> Result<(), Refused>;

    fn end_step(&self, step: &str) -> Result<(), Refused>;

    /// The latest step of the agent since `since_ms` that can still be taken back, but not `own`.
    fn latest_step(&self, since_ms: i64, own: Option<&str>) -> Option<String>;

    /// What [`StepStore::set_outside`] was told about a step that has changed nothing here.
    fn only_outside(&self, step: &str) -> Option<Value>;

    /// Takes a step back, all of it or nothing. One that has changed nothing here only counts as taken back from now on.
    fn undo(&self, step: &str) -> Result<TakenBack, Refused>;
}

/// What a store has taken back, as facts for a language model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TakenBack {
    /// `{kind, title, was}` for each thing, as in the result of `entry.undo`. Empty when there was nothing left to do.
    pub undone: Vec<Value>,
    /// What came back without one of its tags, or a tag that did not come back: `{kind, title, tag}`.
    pub lost: Vec<Value>,
    /// What [`StepStore::set_outside`] was told.
    pub outside: Value,
}

/// Why a store did not do it. Nothing was changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    /// A stable code; `gone` when the step was taken back before or is too old.
    pub code: &'static str,
    /// Facts for a language model: what stands in the way.
    pub data: Value,
}

impl Refused {
    pub fn new(code: &'static str) -> Self {
        Self { code, data: Value::Null }
    }
}
