//! What the skills of the core's own data share: a way into the workspace, the step their changes belong to, and how a
//! refusal of the store reads to a language model.

use iris_core::actions::Args;
use iris_core::steps::{Preview, Refused};
use iris_core::{Cx, Reply};
use iris_store::notes;
use iris_store::refusal::{self, Refusal};
use iris_store::steps::{persistent, refused, refused_draft};
use iris_store::text::NameFault;
use iris_store::workspace::{self, DraftFault, DraftState, Edit, OpenDraft, Origin, Reader, Scope, Table};
use iris_store::Workspace;
use serde_json::{json, Value};
use std::sync::Arc;

/// How much of a value the model sent is said back.
const VALUE_CHARS: usize = 80;

/// The workspace, once the host has opened it.
#[derive(Clone, Default)]
pub(crate) struct Access(pub Option<Arc<Workspace>>);

/// Why something did not happen: the code and the facts for the model.
#[derive(Debug)]
pub(crate) struct No {
    pub code: &'static str,
    pub data: Value,
}

pub(crate) type Outcome<T> = Result<T, No>;

impl No {
    pub fn new(code: &'static str, data: Value) -> Self {
        Self { code, data }
    }

    /// The same about the argument `place`, when it is about one at all.
    pub fn about(mut self, place: &str) -> Self {
        if let Some(at) = self.data.get_mut("at") {
            *at = json!(place);
        }
        self
    }

    /// The same about one of several: `items[14]` makes the field `due_date` to `items[14].due_date`.
    pub fn within(self, place: &str) -> Self {
        let at = format!("{place}.{}", self.data["at"].as_str().unwrap_or_default());
        self.about(&at)
    }

    /// The answer to the user is short: a tool's refusal is for the model, and offline little can be refused.
    pub fn reply(self, cx: &Cx) -> Reply {
        let key = if self.code == "unavailable" { "action_unavailable" } else { "action_failed" };
        Reply::failed(cx.lang.messages.get(key, &[])).with_error(self.code, self.data)
    }
}

impl Access {
    fn open(&self) -> Outcome<&Workspace> {
        self.0.as_deref().ok_or_else(|| No::new("unavailable", json!({})))
    }

    /// Looks at the workspace, or at the draft that the running request builds: its tools see what they have made.
    pub fn read<T>(&self, cx: &Cx, look: impl Fn(&Reader) -> refusal::Result<T>) -> Outcome<T> {
        let ws = self.open()?;
        match self.draft(cx)? {
            Some(draft) => draft.try_read(&look).map_err(no),
            None => persistent(|| ws.try_read(&look), is_busy).map_err(no),
        }
    }

    /// Makes one change as a part of the running request's step: all of it, or nothing when it is refused. Where the user
    /// is to see it first ([`Preview`]), it goes into the draft of the request, which begins with it if there is none.
    pub fn write<T>(&self, cx: &mut Cx, change: impl Fn(&mut Edit) -> refusal::Result<T>) -> Outcome<T> {
        self.write_near(cx, |_| Ok(None), change)
    }

    /// The same for a change that has a place, given by `near`: a workspace too large for a whole draft is rebuilt there.
    pub fn write_near<T>(&self, cx: &mut Cx, near: impl Fn(&Reader) -> refusal::Result<Option<Scope>>, change: impl Fn(&mut Edit) -> refusal::Result<T>) -> Outcome<T> {
        let ws = self.open()?;
        let step = cx.workspace_step().map_err(error_of_a_step)?;
        let (draft, begun) = match (self.draft(cx)?, cx.preview()) {
            (Some(draft), _) => (draft, false),
            (None, Preview::Never) => return persistent(|| ws.try_edit(&step, &change), is_busy).map_err(no),
            (None, Preview::Always) => (self.begin(cx, &near)?, true),
            (None, Preview::WhenLarge) => match persistent(|| ws.try_edit_directly(&step, &change), is_busy) {
                Err(refusal::Error::Store(workspace::Error::Draft(DraftFault::Needed))) => (self.begin(cx, &near)?, true),
                direct => return direct.map_err(no),
            },
        };
        match draft.try_edit(&change) {
            Ok(done) => {
                cx.went_into_draft();
                Ok(done)
            }
            Err(error) => {
                // a call that is refused begins nothing: what the request had changed before stays done
                if begun {
                    drop(draft);
                    self.give_up()?;
                }
                Err(no(error))
            }
        }
    }

    /// Gives up the draft that was just begun.
    fn give_up(&self) -> Outcome<()> {
        let ws = self.open()?;
        let give_up = || match ws.draft()? {
            Some(draft) => ws.abort_draft(&draft.id).map(drop),
            None => Ok(()),
        };
        persistent(give_up, |e| matches!(e, workspace::Error::Busy)).map_err(|error| no(error.into()))
    }

    /// Begins the draft of the running request, or finds the one it has.
    pub fn begin(&self, cx: &mut Cx, near: &dyn Fn(&Reader) -> refusal::Result<Option<Scope>>) -> Outcome<OpenDraft> {
        let ws = self.open()?;
        if let Some(draft) = self.draft(cx)? {
            return Ok(draft);
        }
        // a draft cannot settle which folder is the inbox, so that has to be clear before
        self.inbox(cx)?;
        let step = cx.workspace_step().map_err(error_of_a_step)?;
        let begin = |scope: Option<&Scope>| persistent(|| ws.begin_draft(&step, scope), |e| matches!(e, workspace::Error::Busy));
        let begun = match begin(None) {
            Err(workspace::Error::Draft(DraftFault::TooLarge)) => {
                let scope = persistent(|| ws.try_read(near), is_busy).map_err(no)?;
                scope.map_or(Err(DraftFault::TooLarge.into()), |scope| begin(Some(&scope)))
            }
            begun => begun,
        };
        begun.and_then(|draft| ws.open_draft(&draft.id)).map_err(|error| no(error.into()))
    }

    /// The draft that the running request builds. One of an earlier request that waits for its yes is not meant.
    fn draft(&self, cx: &Cx) -> Outcome<Option<OpenDraft>> {
        let (ws, Some(step)) = (self.open()?, cx.running_step()) else { return Ok(None) };
        let opened = || match ws.draft()? {
            Some(draft) if draft.step_id == step && draft.state == DraftState::Building => ws.open_draft(&draft.id).map(Some),
            _ => Ok(None),
        };
        opened().map_err(|error| no(error.into()))
    }

    /// The inbox, made the first time it is needed. That is the workspace settling in and no part of the request: undoing
    /// the first note leaves the folder, and a note somebody else has put there since does not stand in the way.
    ///
    /// `None` in a draft that has deleted it: only the workspace itself can say which folder is the inbox.
    pub fn inbox(&self, cx: &Cx) -> Outcome<Option<String>> {
        if let Some(id) = self.read(cx, notes::known_inbox)? {
            return Ok(Some(id));
        }
        if self.draft(cx)?.is_some() {
            return Ok(None);
        }
        let ws = self.open()?;
        let name = cx.lang.messages.get("workspace.inbox", &[]);
        let made = || {
            let step = ws.begin_step(Origin::System, None, "")?;
            let made = ws.try_edit(&step, |e| notes::inbox(e, &name));
            ws.end_step(&step)?;
            made
        };
        persistent(made, is_busy).map(Some).map_err(no)
    }
}

fn is_busy(error: &refusal::Error) -> bool {
    matches!(error, refusal::Error::Store(workspace::Error::Busy))
}

fn no(error: refusal::Error) -> No {
    let refusal = match error {
        refusal::Error::Refused(refusal) => refusal,
        refusal::Error::Store(workspace::Error::Draft(fault)) => return error_of_a_step(refused_draft(&fault)),
        refusal::Error::Store(error) => return error_of_a_step(refused(error)),
    };
    let mut data = json!({"at": refusal.field()});
    match &refusal {
        Refusal::NotFound { value, .. } if !value.is_empty() => data["value"] = json!(cut(value)),
        Refusal::Ambiguous { count, .. } => data["count"] = json!(count),
        Refusal::NameTaken { name, .. } | Refusal::Cycle { name, .. } => data["name"] = json!(name),
        Refusal::NotEmpty { name, content, .. } => {
            data["name"] = json!(name);
            for (table, key) in [(Table::Folder, "folders"), (Table::Note, "notes"), (Table::Section, "sections"), (Table::Task, "items")] {
                if let Some(count) = content.get(&table) {
                    data[key] = json!(count);
                }
            }
        }
        Refusal::LongLine { at, .. } => data["line"] = json!(at),
        Refusal::Invalid { fault: Some(fault), .. } => data["reason"] = json!(fault_code(fault)),
        _ => {}
    }
    No::new(refusal.code(), data)
}

fn error_of_a_step(Refused { code, data }: Refused) -> No {
    No::new(code, if data.is_null() { json!({}) } else { data })
}

fn fault_code(fault: &NameFault) -> &'static str {
    match fault {
        NameFault::Empty => "empty",
        NameFault::TooLong { .. } => "too_long",
        NameFault::ControlCharacter => "control_character",
        NameFault::ReversesText => "reverses_text",
    }
}

fn cut(value: &str) -> String {
    value.chars().take(VALUE_CHARS).collect()
}

/// The refusal of a call that leaves out something it needs, as the check of the arguments says it.
pub(crate) fn missing(field: &str) -> No {
    No::new("missing_field", json!({"at": field}))
}

/// A number that is not there, or negative, as `default`.
pub(crate) fn count(args: &Args, name: &str, default: usize) -> usize {
    args.int(name).and_then(|n| usize::try_from(n).ok()).unwrap_or(default)
}

/// `error`, about the argument `place` whatever the store calls it.
pub(crate) fn about(place: &str) -> impl Fn(refusal::Error) -> refusal::Error + '_ {
    move |error| match error {
        refusal::Error::Refused(refusal) => refusal::Error::Refused(refusal.at(place)),
        store => store,
    }
}
