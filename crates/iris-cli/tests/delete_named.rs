//! Offline, the yes to deleting notes is for the notes that were there at the question, as they were. What a sentence
//! can show stands in specs/delete_named.spec.

use iris_cli::Session;
use iris_core::{Entry, EntryKind};
use iris_store::notes::{self, note};
use iris_store::workspace::{Origin, Table};
use serde_json::json;

fn session(notes: &[(&str, &str)]) -> Session {
    let s = Session::new(1_795_006_800_000, "Europe/Berlin", "de");
    notes.iter().for_each(|(id, text)| put(&s, id, text));
    s
}

/// The person writes the note `id`, or gives it another title.
fn put(s: &Session, id: &str, text: &str) {
    let step = s.workspace.begin_step(Origin::User, None, "").unwrap();
    let write = |e: &mut iris_store::workspace::Edit| match e.get(Table::Note, id)? {
        Some(_) => note::rename(e, id, text),
        None => Ok(e.insert(Table::Note, json!({"id": id, "title": text}).as_object().unwrap().clone()).map(drop)?),
    };
    s.workspace.try_edit(&step, write).unwrap();
    s.workspace.end_step(&step).unwrap();
}

fn texts(s: &Session) -> Vec<String> {
    let mut notes = s.workspace.try_read(notes::all).unwrap();
    notes.sort_by(|(a, _), (b, _)| a.id.cmp(&b.id));
    notes.into_iter().map(|(note, _)| note.title).collect()
}

#[test]
fn a_note_written_or_changed_after_the_question_stays() {
    let mut s = session(&[("n1", "Milch kaufen"), ("n2", "Oma anrufen")]);
    assert!(s.say("Lösche alle Notizen").text.contains("alle 2 Notizen"));
    put(&s, "n1", "Tresorcode 4711");
    put(&s, "n3", "Steuer");
    s.say("Ja");
    assert_eq!(texts(&s), ["Tresorcode 4711", "Steuer"]);
}

#[test]
fn a_note_that_says_something_else_by_now_stays() {
    let mut s = session(&[("n1", "Hafermilch testen")]);
    assert!(s.say("Lösche die Notiz Milch").text.contains("„Hafermilch testen“"));
    put(&s, "n1", "Oma anrufen");
    put(&s, "n2", "Milch");
    assert!(s.say("Ja").text.contains("nicht gefunden"));
    assert_eq!(texts(&s), ["Oma anrufen", "Milch"]);
}

#[test]
fn an_entry_changed_after_the_question_stays() {
    for (question, renamed) in [("Leere die Einkaufsliste", "Brot"), ("Lösch die Milch", "Haferflocken")] {
        let mut s = session(&[]);
        let item = |title: &str| {
            let mut entry = Entry::new("l1".into(), EntryKind::ListItem, title, 1_795_006_800_000, "Europe/Berlin");
            entry.collection = "Einkauf".into();
            entry
        };
        s.store.put(item("Hafermilch"));
        s.say(question);
        s.store.put(item(renamed));
        assert!(s.say("Ja").text.contains("auf keiner Liste gefunden"), "{question}");
        assert_eq!(s.store.all(Some(EntryKind::ListItem)).len(), 1, "{question}");
    }
}
