//! What can go wrong with a draft.

use crate::workspace::{Error, Problem};
use rusqlite::ErrorCode;

/// [`DraftFault::Conflicts`] names at most this many rows.
pub(super) const NAMED: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftFault {
    /// There is one already, which has to be decided first.
    Exists,
    /// No draft was made: someone else has changed these rows since the step did.
    Failed(Vec<Problem>),
    /// The change needs a draft, so that the person sees it first, and nothing of it was made. See
    /// [`crate::Workspace::edit_directly`].
    Needed,
    /// The draft does not hold this part of the workspace (see [`super::Scope`]).
    Scope,
    /// Too much data for a draft, also with one folder or list alone.
    TooLarge,
    NoSpace,
    /// It has been decided or given up.
    Gone,
    /// It is being built, although the call needs a preview, or the other way round; or the preview is another revision.
    State,
    /// Its file is missing or damaged.
    Lost,
    /// `meta` is not journaled, so a draft could not bring a change of it back.
    Meta,
    /// Nothing was committed. One entry per row that stands in the way, at most 20 of `total`. A link to a tag
    /// goes by the note or the item.
    Conflicts { rows: Vec<Problem>, total: usize },
}

impl DraftFault {
    /// The code a tool reports.
    pub fn code(&self) -> &'static str {
        match self {
            DraftFault::Exists => "draft_exists",
            DraftFault::Failed(_) => "draft_failed",
            DraftFault::Needed => "draft_needed",
            DraftFault::Scope => "draft_scope",
            DraftFault::TooLarge => "too_large",
            DraftFault::NoSpace => "no_space",
            DraftFault::Gone => "draft_gone",
            DraftFault::State => "draft_state",
            DraftFault::Lost => "draft_lost",
            DraftFault::Meta => "draft_meta",
            DraftFault::Conflicts { .. } => "draft_conflicts",
        }
    }
}

/// An error while a draft begins.
pub(super) fn told(error: Error) -> Error {
    match error {
        Error::Refused(problems) => DraftFault::Failed(problems).into(),
        error => full(error),
    }
}

/// Names the one failure the person can do something about.
pub(super) fn full(error: Error) -> Error {
    match &error {
        Error::Sqlite(e) if e.sqlite_error_code() == Some(ErrorCode::DiskFull) => DraftFault::NoSpace.into(),
        Error::Io(e) if e.kind() == std::io::ErrorKind::StorageFull => DraftFault::NoSpace.into(),
        _ => error,
    }
}

/// An error from the draft's own file.
pub(in crate::workspace) fn in_file(error: Error) -> Error {
    match &error {
        // the only step in there is that of the draft
        Error::StepClosed(_) => DraftFault::State.into(),
        Error::Sqlite(e) if matches!(e.sqlite_error_code(), Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)) => DraftFault::Lost.into(),
        _ => full(error),
    }
}
