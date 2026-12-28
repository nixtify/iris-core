use super::*;

const ALL: Extent = Extent { depth: usize::MAX, lines: usize::MAX, skip: 0 };

/// A branch as lines: folders as `Schule/Mathe (notes at any depth)`, notes as their titles, and `+n` for what is missing.
fn lines(branch: &Branch) -> Vec<String> {
    let mut out = Vec::new();
    for folder in &branch.folders {
        out.push(format!("{} ({})", folder.path.join("/"), folder.total));
        out.extend(lines(folder));
    }
    out.extend(branch.notes.iter().map(|note| note.title.clone()));
    if branch.more > 0 {
        out.push(format!("+{}", branch.more));
    }
    out
}

fn filled() -> Fixture {
    let f = fixture();
    let (maths, school) = (f.folder("Schule/Mathe"), f.folder("Schule"));
    f.folder("Leer");
    for title in ["Brüche", "Terme"] {
        f.note(Some(&maths), title, "");
    }
    f.note(Some(&school), "Elternabend", "");
    f.note(None, "Einkauf", "");
    f
}

fn shown(f: &Fixture, folder: Option<&str>, extent: Extent) -> Vec<String> {
    lines(&f.look(|r| tree(r, folder, Sort::default(), extent)))
}

#[test]
fn the_whole_tree_with_what_every_folder_holds() {
    let f = filled();
    assert_eq!(shown(&f, None, ALL), ["Schule (3)", "Schule/Mathe (2)", "Brüche", "Terme", "Elternabend", "Leer (0)", "Einkauf"]);
    let root = f.look(|r| tree(r, None, Sort::default(), ALL));
    assert_eq!((root.folder, root.total, root.path.len()), (None, 4, 0));
}

#[test]
fn a_part_of_the_tree_begins_at_its_folder() {
    let f = filled();
    let school = f.folder("Schule");
    assert_eq!(shown(&f, Some(&school), ALL), ["Schule/Mathe (2)", "Brüche", "Terme", "Elternabend"]);
    let branch = f.look(|r| tree(r, Some(&school), Sort::default(), ALL));
    assert_eq!((branch.path, branch.folder.unwrap().id), (vec!["Schule".to_string()], school));
    let missing = f.ws.try_read(|r| tree(r, Some("weg"), Sort::default(), ALL));
    assert_eq!(refusal(missing), Refusal::not_found("folder_id", "weg"));
}

#[test]
fn what_is_too_deep_is_counted_where_it_is_missing() {
    let f = filled();
    assert_eq!(shown(&f, None, Extent { depth: 1, ..ALL }), ["Schule (3)", "+4", "Leer (0)", "Einkauf"]);
    assert_eq!(shown(&f, None, Extent { depth: 2, ..ALL }), ["Schule (3)", "Schule/Mathe (2)", "+2", "Elternabend", "Leer (0)", "Einkauf"]);
}

/// Every folder and note is either shown or counted, however little room there is.
#[test]
fn without_room_for_all_the_upper_levels_come_first() {
    let f = filled();
    assert_eq!(shown(&f, None, Extent { lines: 3, ..ALL }), ["Schule (3)", "+4", "Leer (0)", "Einkauf"]);
    assert_eq!(shown(&f, None, Extent { lines: 1, ..ALL }), ["Schule (3)", "+4", "+2"]);
    fn count(branch: &Branch) -> (usize, usize) {
        let below = branch.folders.iter().map(count).fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
        (below.0 + branch.folders.len() + branch.notes.len(), below.1 + branch.more)
    }
    for room in 0..=8 {
        let (shown, more) = count(&f.look(|r| tree(r, None, Sort::default(), Extent { lines: room, ..ALL })));
        assert_eq!((shown, shown + more), (room.min(7), 7), "{room}");
    }
}

#[test]
fn what_was_seen_before_is_passed_over() {
    let f = filled();
    let rest = |skip, lines| shown(&f, None, Extent { skip, lines, depth: 1 });
    assert_eq!(rest(1, 1), ["Leer (0)", "+1"]);
    assert_eq!(rest(2, 1), ["Einkauf"]);
    assert_eq!(rest(3, 1), [""; 0]);
    assert_eq!(rest(99, 1), [""; 0]);
}

#[test]
fn a_folder_keeps_its_order_and_its_pinned_notes_first() {
    let f = filled();
    let maths = f.folder("Schule/Mathe");
    f.change(|e| folder::set_sort(e, &maths, sorted(SortBy::Name, true)));
    assert_eq!(shown(&f, Some(&maths), ALL), ["Terme", "Brüche"]);
    let fractions = f.look(|r| search(r, "Brüche"))[0].id.clone();
    f.change(|e| note::set_pinned(e, &fractions, true));
    assert_eq!(shown(&f, Some(&maths), ALL), ["Brüche", "Terme"]);
}
