//! Clearing up after a crash, once per process and before the first draft of it begins. Afterwards every draft on the
//! disk is one of this process or waits for a decision, so another [`Workspace`] on the same file, such as the one of a
//! broadcast receiver, leaves them alone.

use super::{file, land, record, Draft, DraftFault, DraftState, Why};
use crate::workspace::{Error, Result, Workspace};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

/// The workspaces this process has cleared up. Locked while it does, so nobody begins a draft in the meantime.
static SWEPT: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

impl Workspace {
    /// Clears up if nobody in this process has. Opening the workspace does not fail with it: on a full disk the person
    /// can still read, and the next draft tries again.
    pub(in crate::workspace) fn sweep(&self) -> Result<()> {
        let Some(home) = &self.home else { return Ok(()) };
        let mut swept = SWEPT.lock().unwrap_or_else(PoisonError::into_inner);
        if swept.contains(home) {
            return Ok(());
        }
        let draft = record::load(&self.lock())?;
        let why = draft.as_ref().map(|draft| self.lost_cause(draft)).transpose()?.flatten();
        if let (Some(draft), Some(why)) = (&draft, why) {
            let now = (self.clock)();
            self.transact(|tx| land::give_up(tx, draft, why, now))?;
        }
        file::remove_others(home, draft.filter(|_| why.is_none()).map(|draft| draft.id).as_deref())?;
        swept.insert(home.clone());
        Ok(())
    }

    /// Why nobody can say yes to this draft any more. An error that may pass, such as a locked file, is none.
    fn lost_cause(&self, draft: &Draft) -> Result<Option<Why>> {
        if draft.state == DraftState::Building {
            return Ok(Some(Why::Interrupted));
        }
        match self.open_draft(&draft.id) {
            Ok(_) => Ok(None),
            Err(Error::Draft(DraftFault::Lost)) => Ok(Some(Why::Lost)),
            Err(error) => Err(error),
        }
    }

    /// Lets the next opening clear up as if the app had just started.
    #[cfg(test)]
    pub(in crate::workspace) fn forget_sweep(&self) {
        SWEPT.lock().unwrap().remove(self.home.as_ref().unwrap());
    }
}
