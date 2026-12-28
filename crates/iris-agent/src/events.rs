//! What the user can follow while a turn runs (docs/adr/0008, decision 11): what the model says, and which action is
//! being carried out. What the turn comes to is its return value ([`crate::Outcome`]) and no event.

use crate::stream::TextSink;
use iris_core::modules::step_word;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The result of an action that the user stopped, or that did not begin any more after that.
pub const STOPPED: &str = "stopped";

/// Gets the events of a turn, one at a time and in order. It must return at once: the turn waits for it.
pub type EventSink = Arc<dyn Fn(&Event) + Send + Sync>;

/// One event. `turn` is the host's own name for the turn, `seq` counts from 1 within it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Event {
    pub turn: String,
    pub seq: u32,
    #[serde(flatten)]
    pub what: What,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum What {
    /// Text for the user: all of it so far, each time.
    Say { id: u32, text: String, state: Said },
    /// An action is carried out. Neither its arguments nor its result are named.
    Step {
        id: u32,
        action: String,
        /// What Iris works on, in a word of the turn's language ("Homework").
        #[serde(skip_serializing_if = "Option::is_none")]
        word: Option<&'static str>,
        state: Progress,
        #[serde(skip_serializing_if = "Option::is_none")]
        ok: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Said {
    /// It is still being written.
    Open,
    /// Finished, and the work goes on: it stays, and nothing takes its place. Also an answer, when the user said something
    /// more before it was finished.
    Interim,
    /// Finished: the answer of the turn.
    Answer,
    /// It broke off (no connection, the user stopped it) and is no part of the conversation.
    Dropped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    Started,
    Finished,
}

/// The events of one turn. Cloned freely: every clone counts on in the same turn.
#[derive(Clone, Default)]
pub struct Events(Option<Arc<Line>>);

struct Line {
    turn: String,
    lang: String,
    sink: EventSink,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    seq: u32,
    /// The last id given to a `say` or a `step`.
    id: u32,
    /// The `say` that is being written.
    open: Option<(u32, String)>,
    /// The actions being carried out: their ids and names.
    steps: BTreeMap<u32, String>,
    /// The user stopped the turn: no action is reported any more.
    stopped: bool,
}

impl Line {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The lock is held while the host hears of it, so events never overtake each other.
    fn send(&self, state: &mut State, what: What) {
        state.seq += 1;
        (self.sink)(&Event { turn: self.turn.clone(), seq: state.seq, what });
    }

    fn step(&self, state: &mut State, id: u32, action: &str, progress: Progress, ok: Option<bool>, error: Option<String>) {
        self.send(state, What::Step { id, action: action.to_string(), word: step_word(action, &self.lang), state: progress, ok, error });
    }
}

impl State {
    fn new_id(&mut self) -> u32 {
        self.id += 1;
        self.id
    }
}

impl Events {
    /// `turn`: the host's own name for the turn. `lang`: the language of the words for its steps.
    pub fn new(turn: &str, lang: &str, sink: EventSink) -> Self {
        Self(Some(Arc::new(Line { turn: turn.into(), lang: lang.into(), sink, state: Mutex::default() })))
    }

    /// Where the text of the model's next reply goes while it is written; `None` when nobody listens.
    pub(crate) fn text(&self) -> Option<TextSink> {
        let line = self.0.clone()?;
        Some(Arc::new(move |text: &str| {
            let mut state = line.lock();
            if text.trim().is_empty() && state.open.is_none() {
                return;
            }
            let id = state.open.as_ref().map(|(id, _)| *id).unwrap_or_else(|| state.new_id());
            state.open = Some((id, text.to_string()));
            line.send(&mut state, What::Say { id, text: text.to_string(), state: Said::Open });
        }))
    }

    /// The reply is there: what was written of it becomes `text`, for good. Returns whether the user saw any of it. A
    /// text nobody saw being written may be a thought the model did not mark: it is shown all the same only when it is
    /// `whole`, a reply that calls no tool.
    pub(crate) fn close(&self, text: Option<&str>, said: Said, whole: bool) -> bool {
        let Some(line) = &self.0 else { return false };
        let mut state = line.lock();
        let open = state.open.take();
        let (id, text, said) = match (open, text.filter(|t| !t.trim().is_empty())) {
            (Some((id, _)), Some(text)) => (id, text.to_string(), said),
            (Some((id, shown)), None) => (id, shown, Said::Dropped),
            (None, Some(text)) if whole => (state.new_id(), text.to_string(), said),
            (None, _) => return false,
        };
        line.send(&mut state, What::Say { id, text, state: said });
        said != Said::Dropped
    }

    /// Text that comes in one piece, between two actions.
    pub(crate) fn say(&self, text: &str) {
        if let Some(line) = &self.0 {
            let mut state = line.lock();
            let id = state.new_id();
            line.send(&mut state, What::Say { id, text: text.to_string(), state: Said::Interim });
        }
    }

    /// Carries out `action` with `run` and reports its beginning and its end.
    pub fn step(&self, action: &str, run: impl FnOnce() -> Value) -> Value {
        let Some(line) = &self.0 else { return run() };
        let id = {
            let mut state = line.lock();
            if state.stopped {
                drop(state);
                return run();
            }
            let id = state.new_id();
            state.steps.insert(id, action.to_string());
            line.step(&mut state, id, action, Progress::Started, None, None);
            id
        };
        let result = run();
        let mut state = line.lock();
        // the user may have stopped it, and its end was told then
        if state.steps.remove(&id).is_some() {
            let ok = result["ok"] == true;
            line.step(&mut state, id, action, Progress::Finished, Some(ok), result["error"].as_str().filter(|_| !ok).map(str::to_string));
        }
        drop(state);
        result
    }

    /// The user stopped the turn, and nobody waits any more for the lookups that still run: they end here, and what comes
    /// of them is not reported.
    pub fn stop(&self) {
        let Some(line) = &self.0 else { return };
        let mut state = line.lock();
        state.stopped = true;
        for (id, action) in std::mem::take(&mut state.steps) {
            line.step(&mut state, id, &action, Progress::Finished, Some(false), Some(STOPPED.into()));
        }
    }
}
