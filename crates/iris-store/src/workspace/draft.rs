//! Drafts: a larger rebuild is made in a copy of the workspace, and lands as a whole or not at all. The steps, the file
//! and the numbers are described in `DRAFTS.md` of this crate.

mod build;
mod by_hand;
mod changes;
mod diff;
mod file;
mod fault;
mod land;
mod merged;
mod notice;
mod record;
mod scope;
mod standing;
mod sweep;

pub use diff::{Change, Counts, Diff, Kind};
pub use fault::DraftFault;
pub use notice::{BroughtBack, DraftNotice, Named, Why};
pub use record::{Draft, DraftState};
pub use scope::Scope;

pub(super) use fault::in_file;
#[cfg(test)]
pub(super) use land::bring_back;
pub(super) use land::outdated;
pub(super) use notice::named;
pub(super) use record::{forbid, waits};
pub(super) use scope::is_outside;

use super::journal::Entry;
use super::{journal, step, Edit, Error, Reader, Result, State, Workspace};
use std::path::{Path, PathBuf};

/// How much data a draft may copy, and how large its file may become.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    pub data: i64,
    /// In pages of the draft's file; `None` for as much as there is space.
    pub pages: Option<i64>,
}

impl Default for Limits {
    fn default() -> Self {
        Self { data: 64 * 1024 * 1024, pages: None }
    }
}

/// An open draft, to read and to change like the workspace itself. Get one for each call and let it go afterwards:
/// [`Workspace::open_draft`] is what looks whether the draft still exists.
pub struct OpenDraft {
    /// The draft's file is a workspace of its own, with the step under the same id.
    pub(super) copy: Workspace,
    step: String,
    scope: Option<Scope>,
    /// The reminders the step has set in the workspace, when this was opened.
    standing: Vec<standing::Standing>,
}

impl OpenDraft {
    /// Like [`Workspace::read`].
    pub fn read<T>(&self, f: impl FnOnce(&Reader) -> Result<T>) -> Result<T> {
        self.copy.read(f)
    }

    /// Like [`Workspace::edit`], for the step the draft belongs to. A draft that is previewed refuses it.
    pub fn edit<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> Result<T> {
        self.copy.edit(&self.step, f)
    }

    /// Like [`Workspace::try_read`].
    pub fn try_read<T>(&self, f: impl FnOnce(&Reader) -> crate::refusal::Result<T>) -> crate::refusal::Result<T> {
        self.copy.try_read(f)
    }

    /// Like [`Workspace::try_edit`].
    pub fn try_edit<T>(&self, f: impl FnOnce(&mut Edit) -> crate::refusal::Result<T>) -> crate::refusal::Result<T> {
        self.copy.try_edit(&self.step, f)
    }

    /// The part of the workspace it holds, `None` for all of it.
    pub fn scope(&self) -> Option<&Scope> {
        self.scope.as_ref()
    }

    /// What the draft makes of the workspace as it is now, one line per row, in the order in which they can be written.
    /// `withdrawn` is what the step had changed before the draft.
    fn changes(&self, withdrawn: &[Entry]) -> Result<Vec<Entry>> {
        let mut conn = self.copy.lock();
        let tx = conn.transaction()?;
        let entries = journal::entries(&tx, &self.step)?;
        let reader = Reader::of(&tx, self.scope.is_some());
        let lines = standing::beyond(&reader, &entries, changes::of(&tx, &entries)?, &self.standing)?;
        if self.scope.is_some() { scope::place_outside(&tx, lines, withdrawn) } else { Ok(lines) }
    }

    /// Names the rows of a refusal that the workspace knows no name of any more: the person has deleted them, and the
    /// journal of that is gone too.
    fn name(&self, mut error: Error, lines: &[Entry]) -> Error {
        if let Error::Draft(DraftFault::Conflicts { rows, .. }) = &mut error {
            for problem in rows.iter_mut().filter(|problem| problem.name.is_empty()) {
                let (table, id) = (problem.table, &problem.id);
                let here = self.copy.read(|r| r.get(table, id)).ok().flatten();
                // the draft has deleted it as well
                let line = || lines.iter().find(|line| line.table == table && line.id == *id)?.after.clone();
                let name = |row| self.copy.read(|r| r.name_of(table, &row)).ok();
                problem.name = here.or_else(line).and_then(name).unwrap_or_default();
            }
        }
        error
    }

    fn set_state(&self, state: State) -> Result<()> {
        self.copy.transact(|tx| step::set_state(tx, &self.step, state))
    }
}

impl Workspace {
    /// Begins a draft for the open step `step`. What the step has changed so far moves from the workspace into the
    /// draft, except for the reminders it has set: those stay in both. `near` is where the rebuild begins; only a workspace
    /// too large to be copied needs it, the draft then holds that part alone.
    ///
    /// When this fails, nothing has changed.
    pub fn begin_draft(&self, step: &str, near: Option<&Scope>) -> Result<Draft> {
        self.sweep()?;
        let home = self.home()?;
        {
            let conn = self.lock();
            step::require_open(&conn, step)?;
            if record::load(&conn)?.is_some() {
                return Err(DraftFault::Exists.into());
            }
        }
        let id = uuid::Uuid::new_v4().to_string();
        let begun = build::build(home, &id, step, near, self.limits)
            .and_then(|built| {
                let now = self.now();
                self.transact(|tx| land::withdraw(tx, &id, step, &built, &now))
            })
            .map_err(fault::told);
        match begun {
            Ok(_) => self.watcher.draft_changed(),
            Err(_) => file::remove(home, &id),
        }
        begun
    }

    /// The draft that is being built or waits for a decision. There is at most one.
    pub fn draft(&self) -> Result<Option<Draft>> {
        record::load(&self.lock())
    }

    /// Opens the draft `id` to read or to go on building it.
    pub fn open_draft(&self, id: &str) -> Result<OpenDraft> {
        let (draft, standing) = {
            let conn = self.lock();
            let draft = record::need(&conn, id)?;
            let standing = standing::of(&conn, &draft.step_id)?;
            (draft, standing)
        };
        let mut copy = file::open(self.home()?, &draft, self.limits)?;
        (copy.clock, copy.zone, copy.new_id) = (self.clock.clone(), self.zone.clone(), self.new_id.clone());
        Ok(OpenDraft { copy, step: draft.step_id, scope: draft.scope, standing })
    }

    /// Ends the building: from here on the draft cannot change, and this revision of it can be committed.
    pub fn freeze_draft(&self, id: &str) -> Result<Draft> {
        let open = self.open_draft(id)?;
        // the file first: after a crash in between the draft counts as half built
        open.set_state(State::Kept)?;
        let draft = self.transact(|tx| record::freeze(tx, id))?;
        self.watcher.draft_changed();
        Ok(draft)
    }

    /// Goes on building a draft the person wants changed. Its preview is void.
    pub fn resume_draft(&self, id: &str) -> Result<Draft> {
        let open = self.open_draft(id)?;
        let draft = self.transact(|tx| record::resume(tx, id))?;
        open.set_state(State::Open)?;
        self.watcher.draft_changed();
        Ok(draft)
    }

    /// Brings what the draft changed into the workspace, all of it or nothing: when something stands in the way, the
    /// error names every row ([`DraftFault::Conflicts`]) and the draft stays. `revision` is the one the person said yes
    /// to. The step ends with it and is the latest one from then on. Returns whether "undo" is about it now; false only for a
    /// draft that changed nothing and whose step did nothing else.
    pub fn commit_draft(&self, id: &str, revision: i64) -> Result<bool> {
        self.sweep()?;
        // frozen, so what is read here still holds in the transaction
        let withdrawn = {
            let conn = self.lock();
            record::previewed(&conn, id, Some(revision))?;
            journal::entries(&conn, id)?
        };
        let open = self.open_draft(id)?;
        let lines = open.changes(&withdrawn)?;
        let merged = open.merged_away()?;
        let now = self.now();
        let kept = self
            .transact(|tx| {
                let draft = record::previewed(tx, id, Some(revision))?;
                land::commit(tx, &draft, &lines, &merged, &now)
            })
            .map_err(|error| open.name(fault::full(error), &lines))?;
        self.remove_draft_file(id);
        self.watcher.draft_changed();
        Ok(kept)
    }

    /// The person said no to the preview: nothing of the step's data stays but the reminders it has set. Returns what the
    /// step had changed in the workspace before the draft began, because the person may not expect that to go too. The
    /// step ends with it.
    pub fn reject_draft(&self, id: &str) -> Result<Vec<Named>> {
        let now = (self.clock)();
        let gone = self.transact(|tx| {
            let draft = record::previewed(tx, id, None)?;
            land::reject(tx, &draft, now)
        })?;
        self.remove_draft_file(id);
        self.watcher.draft_changed();
        Ok(gone)
    }

    /// Ends a draft the person has not decided about, because the model failed or the work was stopped. What the step had
    /// changed before the draft began comes back, except for rows the person has changed since. The step stays open.
    pub fn abort_draft(&self, id: &str) -> Result<BroughtBack> {
        let now = self.now();
        let back = self
            .transact(|tx| {
                let draft = record::need(tx, id)?;
                land::bring_back(tx, &draft, &now)
            })
            .map_err(fault::full)?;
        self.remove_draft_file(id);
        self.watcher.draft_changed();
        Ok(back)
    }

    fn home(&self) -> Result<&Path> {
        self.home.as_deref().ok_or_else(|| std::io::Error::from(std::io::ErrorKind::Unsupported).into())
    }

    /// Only tidying: a file without a row is deleted with the next start.
    fn remove_draft_file(&self, id: &str) {
        if let Some(home) = &self.home {
            file::remove(home, id);
        }
    }
}

/// The directory of the drafts inside that of the workspace.
fn directory(home: &Path) -> PathBuf {
    home.join("drafts")
}

impl From<DraftFault> for Error {
    fn from(fault: DraftFault) -> Self {
        Error::Draft(fault)
    }
}
