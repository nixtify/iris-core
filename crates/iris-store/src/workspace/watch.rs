//! Telling the host which tables a change has touched, so that what is on the screen can be read again.

use super::{Table, Workspace};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

type Listener = Arc<dyn Fn(&[Table]) + Send + Sync>;

#[derive(Default)]
pub(super) struct Watcher(Mutex<Option<Listener>>);

thread_local! {
    /// The tables written by the transaction that runs on this thread. Writes are deep inside of undo and drafts, and a
    /// transaction never leaves its thread. One of the workspace may run inside one of a draft, which nobody listens to.
    static WRITTEN: RefCell<BTreeSet<Table>> = const { RefCell::new(BTreeSet::new()) };
}

/// A row of `table` was written.
pub(super) fn note(table: Table) {
    WRITTEN.with_borrow_mut(|written| written.insert(table));
}

/// Runs one transaction and says which tables it wrote.
pub(super) fn noting<T>(run: impl FnOnce() -> T) -> (T, Vec<Table>) {
    // a transaction that panicked, or the migration of a file, has left something here
    WRITTEN.take();
    let result = run();
    (result, WRITTEN.take().into_iter().collect())
}

impl Watcher {
    pub fn tell(&self, tables: &[Table]) {
        if !tables.is_empty() {
            self.call(tables);
        }
    }

    /// A draft was begun, is shown to the person, is built on again or is over. No table says that.
    pub fn draft_changed(&self) {
        self.call(&[]);
    }

    fn call(&self, tables: &[Table]) {
        let listener = self.0.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(listener) = listener {
            listener(tables);
        }
    }
}

impl Workspace {
    /// Calls `listener` after every change made through this workspace, whoever makes it, with the tables it touched.
    /// The change is kept by then and nothing is locked, so it may read. Changes made through another [`Workspace`] on
    /// the same file are not heard here. No table at all: a draft was begun, froze, is built on again or is over; what a
    /// yes wrote comes in a call of its own.
    pub fn on_change(&self, listener: impl Fn(&[Table]) + Send + Sync + 'static) {
        *self.watcher.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(listener));
    }
}
