//! Tags on notes. What a tag itself can do is tested with `crate::tags`.

use super::*;
use crate::tags::{self, Owner};

fn tag(f: &Fixture, note: &str, name: &str) {
    f.change(|e| tags::add(e, Owner::Note, note, name));
}

fn titles(notes: Vec<Note>) -> Vec<String> {
    notes.into_iter().map(|n| n.title).collect()
}

#[test]
fn a_note_shows_its_tags_wherever_it_is_listed() {
    let f = fixture();
    let id = f.note(None, "Klausur", "Binome");
    f.note(None, "Zoo", "");
    for name in ["Woche 10", "\"Eilig\"", "Woche 2"] {
        tag(&f, &id, name);
    }
    let expected = ["\"Eilig\"", "Woche 2", "Woche 10"];
    let listed = f.look(|r| contents(r, None, Sort::default())).notes;
    assert_eq!(listed[0].tags, expected);
    assert!(listed[1].tags.is_empty());
    assert_eq!(f.look(|r| search(r, "binome"))[0].tags, expected);
    assert_eq!(f.look(|r| tagged(r, "woche 2"))[0].tags, expected);
}

#[test]
fn notes_are_found_by_a_tag() {
    let f = fixture();
    let folder = f.folder("Schule");
    let old = f.note(Some(&folder), "Klausur", "");
    let new = f.note(None, "Rechnung", "");
    f.note(None, "Eilig", "Eilig");
    tag(&f, &old, "Eilig");
    tag(&f, &new, "eilig");
    assert_eq!(titles(f.look(|r| tagged(r, " EILIG "))), ["Rechnung", "Klausur"]);
    f.change(|e| tags::remove(e, Owner::Note, &new, "Eilig"));
    assert_eq!(titles(f.look(|r| tagged(r, "Eilig"))), ["Klausur"]);
    assert_eq!(refusal(f.ws.try_read(|r| tagged(r, "Steuer"))), Refusal::not_found("tag", "Steuer"));
}

/// The links go with the notes, the tags stay, and undo brings the links back.
#[test]
fn a_deleted_note_lets_go_of_its_tags() {
    let f = fixture();
    let folder = f.folder("Schule");
    let id = f.note(Some(&folder), "Klausur", "");
    tag(&f, &id, "Eilig");
    let step = f.ws.begin_step(Origin::Agent, None, "").unwrap();
    f.ws.try_edit(&step, |e| folder::delete(e, &folder, true)).unwrap();
    assert!(f.look(|r| tagged(r, "Eilig")).is_empty());
    f.ws.undo(&step).unwrap();
    assert_eq!(titles(f.look(|r| tagged(r, "Eilig"))), ["Klausur"]);
}
