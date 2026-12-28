//! The move of the desktop's notes and lists out of the `entries` table ([`SqliteStore`]) into the workspace. Reminders and
//! timers stay where they are.

use crate::steps::persistent;
use crate::workspace::{self, Edit, Origin};
use crate::{lists, notes, refusal, SqliteStore, Workspace};
use iris_core::EntryKind;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the old table: {0}")]
    Old(#[from] rusqlite::Error),
    #[error("the workspace: {0}")]
    New(#[from] refusal::Error),
}

/// The directory of the workspace that belongs to the database `file`: beside it and named after it, so that two databases
/// in one directory do not share their notes and lists.
pub fn workspace_of(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".workspace");
    name.into()
}

/// Moves every note of `old` into the inbox of `new` and returns how many there were. When a step fails, `old` stays as it
/// is, and the next call goes on where this one ended: a note that is in `new` already is not brought in twice. `inbox`
/// and `untitled` are the names for the folder and for a note without any text ([`notes::import`]).
pub fn notes(old: &SqliteStore, new: &Workspace, inbox: &str, untitled: &str) -> Result<usize, Error> {
    old.hand_over(EntryKind::Note, |entries| import(new, |e| notes::import(e, entries, inbox, untitled)).map_err(Error::New))
}

/// Moves every list item of `old` to the list of its name in `new`, by the same rules as [`notes`]. What was done is done,
/// and the order stays. `unnamed` and `untitled` are the names for a list and for an item without any ([`lists::import`]).
pub fn lists(old: &SqliteStore, new: &Workspace, unnamed: &str, untitled: &str) -> Result<usize, Error> {
    old.hand_over(EntryKind::ListItem, |entries| import(new, |e| lists::import(e, entries, unnamed, untitled)).map_err(Error::New))
}

fn import(ws: &Workspace, bring: impl Fn(&mut Edit) -> refusal::Result<usize>) -> refusal::Result<()> {
    let is_busy = |e: &refusal::Error| matches!(e, refusal::Error::Store(workspace::Error::Busy));
    let step = persistent(|| Ok(ws.begin_step(Origin::Import, None, "")?), is_busy)?;
    let done = persistent(|| ws.try_edit(&step, &bring), is_busy);
    // a step of an import that stays open is in nobody's way
    let _ = ws.end_step(&step);
    done.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iris_core::{Entry, Store};
    use rusqlite::Connection;

    fn entry(id: &str, kind: EntryKind, title: &str) -> Entry {
        Entry::new(id.into(), kind, title, 1_000, "Europe/Berlin")
    }

    /// Two notes and one entry of every other kind.
    fn old() -> SqliteStore {
        let old = SqliteStore::in_memory().unwrap();
        for (id, kind, title) in [
            ("n1", EntryKind::Note, "Fahrradlampe"),
            ("r", EntryKind::Reminder, "Zahnarzt"),
            ("t", EntryKind::Timer, "Tee"),
            ("l", EntryKind::ListItem, "Milch"),
            ("n2", EntryKind::Note, "Idee: ein Hochbeet"),
        ] {
            old.put(entry(id, kind, title));
        }
        old
    }

    fn run(old: &SqliteStore, new: &Workspace) -> Result<usize, Error> {
        notes(old, new, "Eingang", "Ohne Titel")
    }

    fn there(ws: &Workspace) -> Vec<(String, String)> {
        let mut notes: Vec<_> = ws.try_read(notes::all).unwrap().into_iter().map(|(n, _)| (n.id, n.title)).collect();
        notes.sort();
        notes
    }

    fn both() -> Vec<(String, String)> {
        [("n1", "Fahrradlampe"), ("n2", "Idee: ein Hochbeet")].map(|(id, title)| (id.into(), title.into())).into()
    }

    #[test]
    fn the_notes_move_and_everything_else_stays_as_it_is() {
        let (old, new) = (old(), Workspace::in_memory().unwrap());
        let rest: Vec<Entry> = old.all(None).into_iter().filter(|e| e.kind != EntryKind::Note).collect();
        assert_eq!(run(&old, &new).unwrap(), 2);
        assert_eq!((there(&new), old.all(None)), (both(), rest));
        assert!(new.open_steps().unwrap().is_empty());
        // the next start has nothing to do, and nothing that was deleted since then comes back
        let step = new.begin_step(Origin::User, None, "").unwrap();
        new.try_edit(&step, |e| notes::note::delete(e, "n1")).unwrap();
        assert_eq!(run(&old, &new).unwrap(), 0);
        assert_eq!(there(&new), both()[1..]);
    }

    #[test]
    fn the_list_items_move_to_the_list_of_their_name() {
        let (old, new) = (old(), Workspace::in_memory().unwrap());
        for (id, title, list, done) in [("l2", "Brot", "Einkauf", true), ("l3", "Käse", "Einkauf", false)] {
            let mut item = entry(id, EntryKind::ListItem, title);
            (item.collection, item.pending) = (list.into(), !done);
            old.put(item);
        }
        let rest: Vec<Entry> = old.all(None).into_iter().filter(|e| e.kind != EntryKind::ListItem).collect();
        assert_eq!(lists(&old, &new, "Liste", "Ohne Titel").unwrap(), 3);
        assert_eq!(old.all(None), rest);
        let there = |ws: &Workspace| {
            let zone = jiff::tz::TimeZone::UTC;
            let line = |line: &crate::lists::Line| (line.item.id.clone(), line.item.content.title.clone(), line.item.completed_at.is_some());
            let all = |r: &workspace::Reader| {
                let of = |list: crate::lists::List| Ok((list.name, crate::lists::contents(r, &list.id, &zone, None)?.items.iter().map(line).collect::<Vec<_>>()));
                crate::lists::list::all(r)?.into_iter().map(of).collect::<refusal::Result<std::collections::BTreeMap<_, _>>>()
            };
            ws.try_read(all).unwrap()
        };
        let row = |id: &str, title: &str, done| (id.to_string(), title.to_string(), done);
        let moved = there(&new);
        assert_eq!(moved["Einkauf"], [row("l2", "Brot", true), row("l3", "Käse", false)]);
        assert_eq!(moved["Liste"], [row("l", "Milch", false)]);
        // the next start has nothing to do
        assert_eq!(lists(&old, &new, "Liste", "Ohne Titel").unwrap(), 0);
        assert_eq!(there(&new), moved);
    }

    #[test]
    fn a_program_that_ended_between_the_import_and_the_deletion_goes_on_the_next_time() {
        let (old, new) = (old(), Workspace::in_memory().unwrap());
        let entries = old.export(EntryKind::Note).unwrap();
        import(&new, |e| notes::import(e, &entries, "Eingang", "Ohne Titel")).unwrap();
        assert_eq!(run(&old, &new).unwrap(), 2);
        assert_eq!((there(&new), old.export(EntryKind::Note).unwrap().len()), (both(), 0));
    }

    #[test]
    fn a_deletion_that_fails_leaves_every_old_row() {
        let (old, new) = (old(), Workspace::in_memory().unwrap());
        let sql = |old: &SqliteStore, sql: &str| old.0.lock().unwrap().execute_batch(sql).unwrap();
        sql(&old, "CREATE TRIGGER keep BEFORE DELETE ON entries WHEN old.id = 'n2' BEGIN SELECT RAISE(ABORT, 'no'); END");
        assert!(matches!(run(&old, &new), Err(Error::Old(_))));
        assert_eq!(old.export(EntryKind::Note).unwrap().len(), 2, "the first one is back as well");
        sql(&old, "DROP TRIGGER keep");
        assert_eq!(run(&old, &new).unwrap(), 2);
        assert_eq!(there(&new), both());
    }

    #[test]
    fn a_row_that_cannot_be_read_stops_the_move() {
        let (old, new) = (old(), Workspace::in_memory().unwrap());
        old.0.lock().unwrap().execute_batch("UPDATE entries SET created_at = 'gestern' WHERE id = 'n2'").unwrap();
        assert!(matches!(run(&old, &new), Err(Error::Old(_))));
        let rows: i64 = old.0.lock().unwrap().query_row("SELECT count(*) FROM entries", [], |r| r.get(0)).unwrap();
        assert_eq!((rows, there(&new).len()), (5, 0));
    }

    /// Both the import and the deletion belong to what was read: nobody writes a note in between that would be lost.
    #[test]
    fn nobody_else_writes_while_the_notes_move() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("iris.db");
        let old = SqliteStore::open(&file).unwrap();
        old.put(entry("n1", EntryKind::Note, "Fahrradlampe"));
        let other = Connection::open(&file).unwrap();
        other.busy_timeout(std::time::Duration::ZERO).unwrap();
        let moved = old.hand_over(EntryKind::Note, |_| {
            assert!(other.execute("UPDATE entries SET title = 'Fahrradhelm'", []).is_err());
            Ok::<_, Error>(())
        });
        assert_eq!(moved.unwrap(), 1);
    }

    #[test]
    fn a_workspace_is_named_after_its_database() {
        assert_eq!(workspace_of(Path::new("daten/iris.db")), Path::new("daten/iris.db.workspace"));
        assert_ne!(workspace_of(Path::new("iris.db")), workspace_of(Path::new("iris")));
    }
}
