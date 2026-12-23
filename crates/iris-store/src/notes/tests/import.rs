//! Notes from before the workspace, and the inbox they go to.

use super::*;
use crate::SqliteStore;
use iris_core::{Entry, EntryKind};
use rusqlite::Connection;

fn old(id: &str, text: &str, created_at: i64) -> Entry {
    Entry::new(id.into(), EntryKind::Note, text, created_at, "Europe/Berlin")
}

fn bring_in(f: &Fixture, entries: &[Entry]) -> usize {
    f.change(|e| import(e, entries, "Eingang", "Ohne Titel"))
}

/// Id, title, text and time of creation of the notes in the inbox.
fn arrived(f: &Fixture) -> Vec<(String, String, String, i64)> {
    let inbox = f.look(|r| folder::resolve(r, "Eingang"));
    let notes = f.look(|r| names(r, Some(&inbox), Sort::default())).1;
    notes.into_iter().map(|n| (n.id.clone(), n.title, f.body(&n.id), n.created_at)).collect()
}

#[test]
fn old_notes_keep_id_text_and_time() {
    let f = fixture();
    let long = "Der Handwerker kommt am Dienstag zwischen acht und zwölf Uhr und braucht Zugang zum Keller";
    let entries = [
        old("b", "Milch\nBrot", 5_000),
        old("a", long, 4_000),
        old("c", "\n \nZweite\tZeile \r\nmehr", 0),
        old("d", "", 6_000),
        Entry { kind: EntryKind::Reminder, ..old("r", "Müll", 1) },
        Entry { kind: EntryKind::ListItem, ..old("l", "Käse", 1) },
    ];
    assert_eq!(bring_in(&f, &entries), 4);
    let note = |id: &str, title: &str, text: &str, at: i64| (id.to_string(), title.to_string(), text.to_string(), at);
    let expected = [
        note("b", "Milch", "Milch\nBrot", 5_000),
        note("a", "Der Handwerker kommt am Dienstag zwischen acht und zwölf Uhr", long, 4_000),
        note("c", "Zweite Zeile", "\n \nZweite\tZeile \r\nmehr", f.now.load(Ordering::Relaxed)),
        note("d", "Ohne Titel", "", 6_000),
    ];
    assert_eq!(arrived(&f), expected);
    // the import is not a change of the notes
    let inbox = f.look(|r| folder::resolve(r, "Eingang"));
    assert!(f.look(|r| names(r, Some(&inbox), Sort::default())).1.iter().all(|n| n.modified_at == n.created_at));
}

#[test]
fn a_second_run_adds_only_what_is_new() {
    let f = fixture();
    let mut entries = vec![old("a", "Milch", 1), old("b", "Brot", 2)];
    assert_eq!(bring_in(&f, &entries), 2);
    // the person went on working in between
    f.change(|e| note::rename(e, "a", "Einkauf"));
    f.change(|e| note::move_to(e, "b", None));
    let before = f.everything();
    assert_eq!(bring_in(&f, &entries), 0);
    assert_eq!(f.everything(), before);
    entries.push(old("c", "Käse", 3));
    assert_eq!(bring_in(&f, &entries), 1);
}

#[test]
fn one_bad_row_stops_the_whole_import() {
    let f = fixture();
    let refused = f.refused(|e| import(e, &[old("a", "Milch", 1), old("", "Brot", 2)], "Eingang", "Ohne Titel"));
    assert_eq!(refused, Refusal::invalid("id"));
}

#[test]
fn without_notes_there_is_no_inbox() {
    let f = fixture();
    assert_eq!(bring_in(&f, &[Entry { kind: EntryKind::Timer, ..old("t", "Tee", 1) }]), 0);
    assert!(f.everything().is_empty());
}

#[test]
fn the_title_is_the_start_of_the_text() {
    let sixty = "a".repeat(60);
    for (text, title) in [
        ("Milch", Some("Milch")),
        ("  Was? Wann!  ", Some("Was? Wann!")),
        (&format!("{sixty} b"), Some(sixty.as_str())),
        (&format!("{sixty}b"), Some(sixty.as_str())),
        (&format!("Siehe {sixty}"), Some(&format!("Siehe {}", "a".repeat(54)))),
        (" \n\u{200b}\n", None),
    ] {
        assert_eq!(title_of(text).as_deref(), title, "{text:?}");
    }
}

#[test]
fn the_inbox_is_known_by_its_id() {
    let f = fixture();
    let id = f.change(|e| inbox(e, "Eingang"));
    // another language, another name, another place
    assert_eq!(f.change(|e| inbox(e, "Inbox")), id);
    let folder = f.folder("Schule");
    f.change(|e| folder::rename(e, &id, "Ablage").and(folder::move_to(e, &id, Some(&folder))));
    assert_eq!(f.change(|e| inbox(e, "Eingang")), id);
    assert_eq!(f.everything().len(), 2);
}

#[test]
fn a_deleted_inbox_comes_back() {
    let f = fixture();
    let first = f.change(|e| inbox(e, "Eingang"));
    f.change(|e| folder::delete(e, &first, true));
    let second = f.change(|e| inbox(e, "Eingang"));
    assert_ne!(first, second);
    assert_eq!(f.change(|e| inbox(e, "Eingang")), second);
}

#[test]
fn a_folder_with_the_name_of_the_inbox_becomes_it() {
    let f = fixture();
    f.folder("Schule/Eingang");
    let own = f.folder("EINGANG");
    assert_eq!(f.change(|e| inbox(e, "Eingang")), own);
    f.change(|e| folder::rename(e, &own, "Ablage"));
    assert_eq!(f.change(|e| inbox(e, "Eingang")), own);
}

/// The desktop's file, as the app's own helper (version 3) also leaves it.
#[test]
fn a_file_of_version_3_arrives_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("iris-local.db");
    let raw = Connection::open(&path).unwrap();
    raw.execute_batch(
        "CREATE TABLE entries(id TEXT PRIMARY KEY NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL, collection_name TEXT NOT NULL, due_at INTEGER, zone TEXT NOT NULL, repeat_rule TEXT NOT NULL, pending INTEGER NOT NULL, anchor_time TEXT NOT NULL, created_at INTEGER NOT NULL DEFAULT 0, remaining_ms INTEGER NOT NULL DEFAULT 0, duration_ms INTEGER NOT NULL DEFAULT 0);
         INSERT INTO entries VALUES('n2', 'NOTE', 'Fahrrad: Kette ölen', '', NULL, 'Europe/Berlin', '', 1, '', 42, 0, 0);
         INSERT INTO entries VALUES('l', 'LIST_ITEM', 'Brot', 'Einkauf', NULL, 'Europe/Berlin', '', 1, '', 43, 0, 0);
         INSERT INTO entries VALUES('r', 'REMINDER', 'Müll', '', 99, 'Europe/Berlin', 'weekly', 1, '08:00', 44, 0, 0);
         INSERT INTO entries VALUES('n1', 'NOTE', 'WLAN im Gartenhaus', '', NULL, 'Europe/Berlin', '', 0, '', 41, 0, 0);
         INSERT INTO entries VALUES('t', 'TIMER', 'Tee', '', 99, 'Europe/Berlin', '', 1, '', 45, 0, 300000);",
    )
    .unwrap();
    let store = SqliteStore::open(&path).unwrap();
    let f = fixture();
    for expected in [2, 0] {
        assert_eq!(bring_in(&f, &store.export(EntryKind::Note).unwrap()), expected);
    }
    let note = |id: &str, text: &str, at| (id.to_string(), text.to_string(), text.to_string(), at);
    assert_eq!(arrived(&f), [note("n2", "Fahrrad: Kette ölen", 42), note("n1", "WLAN im Gartenhaus", 41)]);
    // a row that cannot be read is an error and does not go missing
    raw.execute("INSERT INTO entries(id, kind, title, collection_name, zone, repeat_rule, pending, anchor_time) VALUES('n3', 'NOTE', x'ff', '', '', '', 1, '')", []).unwrap();
    assert!(store.export(EntryKind::Note).is_err());
}
