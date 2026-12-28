//! `iris --db <file>`: what it keeps, and where the notes of an older version go. Invented examples; now is Wednesday,
//! 2026-11-18, 14:00 in Berlin.

use iris_cli::Session;
use iris_core::{Entry, EntryKind, Store};
use iris_store::{notes, SqliteStore};
use std::path::Path;
use std::process::{Command, Output};

const NOW: i64 = 1_795_006_800_000;

fn open(file: &Path) -> Session {
    Session::on_files(NOW, "Europe/Berlin", "de", file).unwrap()
}

fn titles(s: &Session) -> Vec<String> {
    let mut titles: Vec<String> = s.workspace.try_read(notes::all).unwrap().into_iter().map(|(n, _)| n.title).collect();
    titles.sort();
    titles
}

fn old(file: &Path, entries: &[(EntryKind, &str)]) {
    let store = SqliteStore::open(file).unwrap();
    for (n, (kind, title)) in entries.iter().enumerate() {
        store.put(Entry::new(format!("e{n}"), *kind, *title, NOW - 1_000, "Europe/Berlin"));
    }
}

fn iris(file: &Path, sentence: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_iris")).args(["--db", file.to_str().unwrap(), sentence]).env_remove("IRIS_DB").env_remove("IRIS_BRAIN_DIR").output().unwrap()
}

#[test]
fn the_notes_of_an_older_version_are_read_out_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("iris.db");
    old(&file, &[(EntryKind::Note, "Fahrradlampe"), (EntryKind::ListItem, "Milch"), (EntryKind::Note, "Hochbeet")]);
    for _ in 0..2 {
        let mut s = open(&file);
        assert_eq!(s.say("Was steht in meinen Notizen?").text, "Deine 2 Notizen: Fahrradlampe, Hochbeet.");
        assert_eq!(s.store.all(None), []);
    }
    let mut s = open(&file);
    s.say("Notiere Gießkanne");
    drop(s);
    assert_eq!(titles(&open(&file)), ["Fahrradlampe", "Gießkanne", "Hochbeet"]);
}

/// Every item goes to its list in the workspace, once, with whether it is done.
#[test]
fn the_lists_of_an_older_version_are_there_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("iris.db");
    let store = SqliteStore::open(&file).unwrap();
    for (n, (list, title, open)) in [("Einkauf", "Milch", true), ("Einkauf", "Brot", false), ("Baumarkt", "Schrauben", true)].into_iter().enumerate() {
        let mut item = Entry::new(format!("e{n}"), EntryKind::ListItem, title, NOW - 1_000 + n as i64, "Europe/Berlin");
        (item.collection, item.pending) = (list.into(), open);
        store.put(item);
    }
    drop(store);
    for _ in 0..2 {
        let mut s = open(&file);
        let mut items: Vec<_> = iris_cli::lists::all(&s.workspace).into_iter().map(|item| (item.list, item.line.item.content.title, item.line.item.completed_at.is_none())).collect();
        items.sort();
        assert_eq!(items, [("Baumarkt".into(), "Schrauben".into(), true), ("Einkauf".into(), "Brot".into(), false), ("Einkauf".into(), "Milch".to_string(), true)]);
        assert_eq!(s.store.all(None), []);
        assert_eq!(s.say("Was steht auf der Einkaufsliste?").text, "Auf der Liste Einkauf steht: Milch.");
    }
}

#[test]
fn two_databases_in_one_directory_keep_their_notes_apart() {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("eins.db"), dir.path().join("zwei.db"));
    old(&one, &[(EntryKind::Note, "Fahrradlampe")]);
    old(&two, &[(EntryKind::Note, "Hochbeet")]);
    assert_eq!((titles(&open(&one)), titles(&open(&two))), (vec!["Fahrradlampe".to_string()], vec!["Hochbeet".to_string()]));
}

#[test]
fn the_program_ends_with_a_message_when_the_notes_cannot_move() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("iris.db");
    old(&file, &[(EntryKind::Note, "Fahrradlampe")]);
    // something else lies where the workspace belongs
    let place = dir.path().join("iris.db.workspace");
    std::fs::write(&place, "").unwrap();
    let stopped = iris(&file, "Was steht in meinen Notizen?");
    assert_eq!((stopped.status.code(), stopped.stdout.len()), (Some(1), 0), "{stopped:?}");
    assert!(String::from_utf8_lossy(&stopped.stderr).contains("iris.db.workspace"), "{stopped:?}");
    assert_eq!(SqliteStore::open(&file).unwrap().export(EntryKind::Note).unwrap().len(), 1);
    std::fs::remove_file(&place).unwrap();
    let runs = iris(&file, "Was steht in meinen Notizen?");
    assert!(String::from_utf8_lossy(&runs.stdout).contains("Deine Notiz: Fahrradlampe."), "{runs:?}");
}
