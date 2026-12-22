//! One note: its title, its text, its place.

use super::*;
use crate::text::NameFault;

const LIST: &str = "# Einkauf\n- [ ] Milch\n- [x] Brot\n- [ ] Käse";

#[test]
fn a_note_keeps_its_text_as_it_is() {
    let f = fixture();
    let folder = f.folder("Schule");
    let text = "  **fett** \"/\\\r\n\t- [ ] 👨‍👩‍👧\n\n";
    let id = f.note(Some(&folder), " Was? Wann: a/b ", text);
    assert_eq!(f.body(&id), text);
    let note = f.look(|r| contents(r, Some(&folder), Sort::default())).notes.remove(0);
    let expected = Note { id, folder_id: Some(folder), title: "Was? Wann: a/b".into(), pinned: false, tags: vec![], created_at: note.created_at, modified_at: note.created_at };
    assert_eq!(note, expected);
}

#[test]
fn a_note_is_renamed_moved_pinned_and_deleted() {
    let f = fixture();
    let folder = f.folder("Schule");
    let id = f.note(None, "Binome", "a² + 2ab + b²");
    f.change(|e| note::rename(e, &id, "Binomische Formeln"));
    f.change(|e| note::move_to(e, &id, Some(&folder)));
    f.change(|e| note::set_pinned(e, &id, true));
    let note = f.look(|r| contents(r, Some(&folder), Sort::default())).notes.remove(0);
    assert_eq!((note.title.as_str(), note.pinned), ("Binomische Formeln", true));
    f.change(|e| note::set_pinned(e, &id, false));
    f.change(|e| note::move_to(e, &id, None));
    let note = f.look(|r| contents(r, None, Sort::default())).notes.remove(0);
    assert_eq!((note.folder_id, note.pinned), (None, false));
    assert_eq!(f.body(&id), "a² + 2ab + b²");
    f.change(|e| note::delete(e, &id));
    assert_eq!(refusal(f.ws.try_read(|r| note::read(r, &id, 1, 1))), Refusal::not_found("id", &id));
}

#[test]
fn a_bad_title_is_refused() {
    let f = fixture();
    let id = f.note(None, "Einkauf", "");
    let long = "ü".repeat(201);
    for (title, fault) in [
        ("\u{200b}", NameFault::Empty),
        ("a\tb", NameFault::ControlCharacter),
        ("a\u{2066}b", NameFault::ReversesText),
        (long.as_str(), NameFault::TooLong { max: 200 }),
    ] {
        let expected = Refusal::Invalid { field: "title".into(), fault: Some(fault) };
        assert_eq!(f.refused(|e| note::create(e, None, title, "")), expected);
        assert_eq!(f.refused(|e| note::rename(e, &id, title)), expected);
    }
}

#[test]
fn a_note_or_folder_that_does_not_exist_is_not_found() {
    let f = fixture();
    let id = f.note(None, "Einkauf", "");
    let gone = Refusal::not_found("id", "weg");
    assert_eq!(f.refused(|e| note::rename(e, "weg", "x")), gone);
    assert_eq!(f.refused(|e| note::move_to(e, "weg", None)), gone);
    assert_eq!(f.refused(|e| note::set_pinned(e, "weg", true)), gone);
    assert_eq!(f.refused(|e| note::reorder(e, "weg", Slot::Last)), gone);
    assert_eq!(f.refused(|e| note::reorder(e, "weg", Slot::After("weg"))), gone);
    assert_eq!(f.refused(|e| note::append(e, "weg", "x")), gone);
    assert_eq!(f.refused(|e| note::replace(e, "weg", "x", "y")), gone);
    assert_eq!(f.refused(|e| note::delete(e, "weg")), gone);
    assert_eq!(about(&f.refused(|e| note::create(e, Some("weg"), "x", ""))), ("not_found", "folder_id"));
    assert_eq!(about(&f.refused(|e| note::move_to(e, &id, Some("weg")))), ("not_found", "folder_id"));
    assert_eq!(f.refused(|e| note::reorder(e, &id, Slot::After("weg"))), Refusal::not_found("after", "weg"));
}

#[test]
fn reads_a_range_of_lines_and_says_how_many_there_are() {
    let f = fixture();
    let id = f.note(None, "Einkauf", LIST);
    let read = |first, count| f.look(|r| note::read(r, &id, first, count));
    assert_eq!(read(1, usize::MAX), note::Lines { text: LIST.into(), first: 1, total: 4 });
    assert_eq!(read(2, 2), note::Lines { text: "- [ ] Milch\n- [x] Brot\n".into(), first: 2, total: 4 });
    assert_eq!(read(4, 10).text, "- [ ] Käse");
    assert_eq!(read(5, 10), note::Lines { text: String::new(), first: 5, total: 4 });
    assert_eq!(refusal(f.ws.try_read(|r| note::read(r, &id, 0, 1))), Refusal::invalid("first"));
    let empty = f.note(None, "leer", "");
    assert_eq!(f.look(|r| note::read(r, &empty, 1, 10)).total, 0);
}

/// What was read can be sent back as a passage, whatever ends the lines.
#[test]
fn lines_come_as_they_are_stored() {
    let f = fixture();
    let id = f.note(None, "Einkauf", "Milch\r\nBrot\r\nKäse\n");
    let lines = f.look(|r| note::read(r, &id, 1, 2));
    assert_eq!((lines.text.as_str(), lines.total), ("Milch\r\nBrot\r\n", 3));
    f.change(|e| note::replace(e, &id, &lines.text, ""));
    assert_eq!(f.body(&id), "Käse\n");
}

/// The model sends `\n` whatever it has read.
#[test]
fn a_change_brings_line_ends_into_one_form() {
    let f = fixture();
    let id = f.note(None, "Einkauf", "Milch\r\nBrot\r\nKäse");
    f.change(|e| note::replace(e, &id, "Milch\nBrot", "Milch\r\nButter"));
    assert_eq!(f.body(&id), "Milch\nButter\nKäse");
    let id = f.note(None, "Einkauf", "Milch\r\nBrot");
    f.change(|e| note::append(e, &id, "Käse\r\nQuark"));
    assert_eq!(f.body(&id), "Milch\nBrot\nKäse\nQuark");
}

#[test]
fn text_is_added_on_a_new_line() {
    let f = fixture();
    for (body, text, expected) in [
        ("Milch", "Brot", "Milch\nBrot"),
        ("Milch\n", "Brot\n", "Milch\nBrot\n"),
        ("", "Brot", "Brot"),
        ("Milch", "\nBrot", "Milch\n\nBrot"),
        ("Milch", "", "Milch"),
    ] {
        let id = f.note(None, "Einkauf", body);
        f.change(|e| note::append(e, &id, text));
        assert_eq!(f.body(&id), expected);
    }
}

#[test]
fn a_passage_is_replaced_where_it_occurs_once() {
    let f = fixture();
    let id = f.note(None, "Einkauf", LIST);
    f.change(|e| note::replace(e, &id, "[ ] Käse", "[x] Käse"));
    f.change(|e| note::replace(e, &id, "- [x] Brot\n", ""));
    assert_eq!(f.body(&id), "# Einkauf\n- [ ] Milch\n- [x] Käse");

    let ambiguous = |count| Refusal::Ambiguous { field: "passage".into(), count };
    assert_eq!(f.refused(|e| note::replace(e, &id, "- [", "")), ambiguous(2));
    assert_eq!(f.refused(|e| note::replace(e, &id, "Butter", "")), Refusal::not_found("passage", "Butter"));
    // case and accents count here
    assert_eq!(f.refused(|e| note::replace(e, &id, "käse", "")), Refusal::not_found("passage", "käse"));
    assert_eq!(f.refused(|e| note::replace(e, &id, "", "x")), Refusal::invalid("passage"));
    // two places that share characters are two places
    let id = f.note(None, "ä", "äää");
    assert_eq!(f.refused(|e| note::replace(e, &id, "ää", "")), ambiguous(2));
}
