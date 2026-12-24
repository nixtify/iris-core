//! What the tests share: a workspace with a clock they set, and short ways to change and look.

mod folders;
mod hits;
mod import;
mod listing;
mod preview;
mod rewrite;
mod search;
mod single;
mod tagging;
mod tree;

use super::*;
use crate::refusal::{Error, Refusal, Result};
use crate::workspace::{Edit, Origin, Reader, Row, Slot, Table};
use crate::Workspace;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

const START: i64 = 1_800_000_000_000;

struct Fixture {
    ws: Workspace,
    now: Arc<AtomicI64>,
}

fn fixture() -> Fixture {
    let now = Arc::new(AtomicI64::new(START));
    let clock = now.clone();
    Fixture { ws: Workspace::in_memory().unwrap().with_clock(move || clock.load(Ordering::Relaxed)), now }
}

impl Fixture {
    /// One change as a step of its own, a second after the one before.
    fn try_change<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> Result<T> {
        self.now.fetch_add(1_000, Ordering::Relaxed);
        let step = self.ws.begin_step(Origin::Agent, None, "").unwrap();
        let out = self.ws.try_edit(&step, f);
        self.ws.end_step(&step).unwrap();
        out
    }

    fn change<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> T {
        self.try_change(f).unwrap()
    }

    fn look<T>(&self, f: impl FnOnce(&Reader) -> Result<T>) -> T {
        self.ws.try_read(f).unwrap()
    }

    /// A folder at the path, with those above it.
    fn folder(&self, path: &str) -> String {
        self.change(|e| {
            let mut at: Option<String> = None;
            for name in path.split('/') {
                at = Some(match folder::child(e, at.as_deref(), name)? {
                    Some(id) => id,
                    None => folder::create(e, at.as_deref(), name, Sort::default())?,
                });
            }
            Ok(at.unwrap())
        })
    }

    fn note(&self, folder: Option<&str>, title: &str, body: &str) -> String {
        self.change(|e| note::create(e, folder, title, body))
    }

    fn body(&self, id: &str) -> String {
        self.look(|r| note::read(r, id, 1, usize::MAX)).text
    }

    /// The names of the folders and then the titles of the notes in a folder.
    fn names(&self, folder: Option<&str>, top_level: Sort) -> Vec<String> {
        let (folders, notes) = self.look(|r| names(r, folder, top_level));
        let Listing { folders: folder_lines, notes: note_lines } = self.look(|r| contents(r, folder, top_level));
        assert!(folder_lines.iter().map(|line| &line.folder).eq(&folders) && note_lines.iter().map(|line| &line.note).eq(&notes));
        folders.into_iter().map(|f| f.name).chain(notes.into_iter().map(|n| n.title)).collect()
    }

    /// Runs `f` and checks that it is refused and changes nothing.
    fn refused<T: std::fmt::Debug>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> Refusal {
        let before = self.everything();
        let refusal = refusal(self.try_change(f));
        assert_eq!(self.everything(), before);
        refusal
    }

    fn everything(&self) -> Vec<Row> {
        let ids = |r: &Reader, table: Table| r.rows(&format!("SELECT id FROM {} ORDER BY id", table.name()), [], |r| r.get::<_, String>(0));
        self.look(|r| {
            let mut rows = Vec::new();
            for table in [Table::Folder, Table::Note] {
                for id in ids(r, table)? {
                    rows.push(r.need(table, &id)?);
                }
            }
            Ok(rows)
        })
    }
}

fn refusal<T: std::fmt::Debug>(result: Result<T>) -> Refusal {
    match result {
        Err(Error::Refused(refusal)) => refusal,
        other => panic!("not refused: {other:?}"),
    }
}

/// Code and field of a refusal.
fn about(refusal: &Refusal) -> (&str, &str) {
    (refusal.code(), refusal.field())
}

fn sorted(by: SortBy, desc: bool) -> Sort {
    Sort { by, desc }
}
