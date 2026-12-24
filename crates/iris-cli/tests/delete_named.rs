//! Offline, the yes to deleting notes is for the notes that were there at the question, as they were. What a sentence
//! can show stands in specs/delete_named.spec.

use iris_cli::Session;
use iris_core::{Entry, EntryKind};

fn session(notes: &[(&str, &str)]) -> Session {
    let s = Session::new(1_795_006_800_000, "Europe/Berlin", "de");
    notes.iter().for_each(|(id, text)| put(&s, id, text));
    s
}

fn put(s: &Session, id: &str, text: &str) {
    s.store.put(Entry::new(id.into(), EntryKind::Note, text, 1_795_006_800_000, "Europe/Berlin"));
}

fn texts(s: &Session) -> Vec<String> {
    s.store.all(Some(EntryKind::Note)).into_iter().map(|n| n.title).collect()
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
