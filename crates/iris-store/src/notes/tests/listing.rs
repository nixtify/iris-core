//! The order in which a folder shows what it holds.

use super::*;

#[test]
fn every_order_works_both_ways() {
    let f = fixture();
    let b = f.folder("Ordner 10");
    f.folder("ordner 2");
    f.note(None, "Zoo", "");
    let changed = f.note(None, "Notiz 10", "");
    f.note(None, "Äpfel", "");
    f.note(None, "notiz 2", "");
    f.change(|e| note::append(e, &changed, "x"));
    f.change(|e| folder::rename(e, &b, "Ordner 11"));
    for (by, folders, notes) in [
        (SortBy::Manual, ["Ordner 11", "ordner 2"], ["Zoo", "Notiz 10", "Äpfel", "notiz 2"]),
        (SortBy::Name, ["ordner 2", "Ordner 11"], ["Äpfel", "notiz 2", "Notiz 10", "Zoo"]),
        (SortBy::Created, ["Ordner 11", "ordner 2"], ["Zoo", "Notiz 10", "Äpfel", "notiz 2"]),
        (SortBy::Modified, ["ordner 2", "Ordner 11"], ["Zoo", "Äpfel", "notiz 2", "Notiz 10"]),
    ] {
        assert_eq!(f.names(None, sorted(by, false)), [&folders[..], &notes[..]].concat(), "{by:?}");
        // folders stay in front
        let backwards: Vec<&str> = folders.into_iter().rev().chain(notes.into_iter().rev()).collect();
        assert_eq!(f.names(None, sorted(by, true)), backwards, "{by:?}");
    }
}

#[test]
fn pinned_notes_come_first_in_every_order() {
    let f = fixture();
    let ids = ["a", "b", "c", "d"].map(|title| f.note(None, title, ""));
    f.change(|e| note::set_pinned(e, &ids[1], true).and(note::set_pinned(e, &ids[2], true)));
    for by in [SortBy::Manual, SortBy::Name, SortBy::Created] {
        assert_eq!(f.names(None, sorted(by, false)), ["b", "c", "a", "d"], "{by:?}");
        assert_eq!(f.names(None, sorted(by, true)), ["c", "b", "d", "a"], "{by:?}");
    }
}

#[test]
fn a_folder_keeps_its_own_order() {
    let f = fixture();
    let folder = f.folder("Schule");
    for title in ["b", "a"] {
        f.note(Some(&folder), title, "");
        f.note(None, title, "");
    }
    f.change(|e| folder::set_sort(e, &folder, sorted(SortBy::Name, false)));
    assert_eq!(f.names(Some(&folder), Sort::default()), ["a", "b"]);
    assert_eq!(f.names(None, Sort::default()), ["Schule", "b", "a"]);
    f.change(|e| folder::set_sort(e, &folder, sorted(SortBy::Name, true)));
    assert_eq!(f.names(Some(&folder), Sort::default()), ["b", "a"]);
    assert_eq!(refusal(f.ws.try_read(|r| contents(r, Some("weg"), Sort::default()))), Refusal::not_found("folder_id", "weg"));
}

#[test]
fn notes_are_put_in_order_by_hand() {
    let f = fixture();
    let ids = ["a", "b", "c"].map(|title| f.note(None, title, ""));
    f.change(|e| note::reorder(e, &ids[0], Slot::Last));
    f.change(|e| note::reorder(e, &ids[2], Slot::First));
    assert_eq!(f.names(None, Sort::default()), ["c", "b", "a"]);
}

#[test]
fn orders_have_names() {
    for by in [SortBy::Manual, SortBy::Name, SortBy::Created, SortBy::Modified] {
        assert_eq!(SortBy::from_name(by.name()), Some(by));
    }
    assert_eq!(SortBy::from_name("due"), None);
}

#[test]
fn a_folder_counts_the_notes_at_every_depth() {
    let f = fixture();
    let deep = f.folder("Schule/Mathe/Klausuren");
    let math = f.folder("Schule/Mathe");
    let school = f.folder("Schule");
    f.folder("Leer/Auch leer");
    for folder in [None, Some(&school), Some(&deep), Some(&deep)] {
        f.note(folder.map(String::as_str), "x", "");
    }
    let counts = |folder: Option<&str>| {
        let lines = f.look(|r| contents(r, folder, sorted(SortBy::Name, false))).folders;
        lines.into_iter().map(|line| (line.folder.name, line.notes)).collect::<Vec<_>>()
    };
    let expected = |lines: &[(&str, usize)]| lines.iter().map(|(name, notes)| (name.to_string(), *notes)).collect::<Vec<_>>();
    assert_eq!(counts(None), expected(&[("Leer", 0), ("Schule", 3)]));
    assert_eq!(counts(Some(&school)), expected(&[("Mathe", 2)]));
    assert_eq!(counts(Some(&math)), expected(&[("Klausuren", 2)]));
    assert_eq!(counts(Some(&deep)), []);
}

#[test]
fn deep_folders_are_no_problem() {
    let f = fixture();
    let deep = f.folder(&vec!["a"; 300].join("/"));
    f.note(Some(&deep), "x", "Milch");
    assert_eq!(f.look(|r| contents(r, None, Sort::default())).folders[0].notes, 1);
    assert_eq!(f.look(|r| hits(r, "milch")).first[0].path, vec!["a"; 300]);
}

#[test]
fn all_folders_come_as_a_tree_in_the_order_of_each_folder() {
    let f = fixture();
    let school = f.folder("Schule");
    for path in ["Schule/Mathe", "Schule/Bio", "Schule/Mathe/Klasse 10", "Schule/Mathe/Klasse 9", "Arbeit"] {
        f.folder(path);
    }
    f.note(Some(&school), "Termine", "");
    let shown = |sort| f.look(|r| folders(r, sort)).into_iter().map(|(folder, depth)| (depth, folder.name)).collect::<Vec<_>>();
    let tree = |lines: &[(usize, &str)]| lines.iter().map(|(depth, name)| (*depth, name.to_string())).collect::<Vec<_>>();
    assert_eq!(shown(sorted(SortBy::Manual, false)), tree(&[(0, "Schule"), (1, "Mathe"), (2, "Klasse 10"), (2, "Klasse 9"), (1, "Bio"), (0, "Arbeit")]));
    // the order asked for is that of the top level; every folder keeps its own
    f.change(|e| folder::set_sort(e, &school, sorted(SortBy::Name, false)));
    assert_eq!(shown(sorted(SortBy::Name, false)), tree(&[(0, "Arbeit"), (0, "Schule"), (1, "Bio"), (1, "Mathe"), (2, "Klasse 10"), (2, "Klasse 9")]));
    assert_eq!(fixture().look(|r| folders(r, Sort::default())), []);
}
