use super::*;
use crate::text::NameFault;

#[test]
fn a_folder_is_created_renamed_and_moved() {
    let f = fixture();
    let school = f.folder("Schule");
    let maths = f.change(|e| folder::create(e, None, "  Mathe ", sorted(SortBy::Name, true)));
    let made = f.look(|r| contents(r, None, Sort::default())).folders;
    assert_eq!((made[1].name.as_str(), made[1].sort), ("Mathe", sorted(SortBy::Name, true)));
    f.change(|e| folder::rename(e, &maths, "Mathematik"));
    f.change(|e| folder::move_to(e, &maths, Some(&school)));
    assert_eq!(f.look(|r| folder::path_of(r, &maths)), "Schule/Mathematik");
    f.change(|e| folder::move_to(e, &maths, None));
    assert_eq!(f.names(None, Sort::default()), ["Schule", "Mathematik"]);
}

#[test]
fn a_bad_name_is_refused() {
    let f = fixture();
    let id = f.folder("Schule");
    f.folder("Straße");
    let long = "a".repeat(81);
    for (name, fault) in [
        ("", Some(NameFault::Empty)),
        (" ", Some(NameFault::Empty)),
        ("a\nb", Some(NameFault::ControlCharacter)),
        ("a\u{202e}b", Some(NameFault::ReversesText)),
        (long.as_str(), Some(NameFault::TooLong { max: 80 })),
        ("Schule/Mathe", None),
    ] {
        let expected = Refusal::Invalid { field: "name".into(), fault };
        assert_eq!(f.refused(|e| folder::create(e, None, name, Sort::default())), expected, "{name:?}");
        assert_eq!(f.refused(|e| folder::rename(e, &id, name)), expected, "{name:?}");
    }
    // a hidden character makes no other name
    assert_eq!(about(&f.refused(|e| folder::create(e, None, "Schule\u{200b}", Sort::default()))), ("name_taken", "name"));
    let taken = Refusal::NameTaken { field: "name".into(), name: "STRASSE".into() };
    assert_eq!(f.refused(|e| folder::create(e, None, " STRASSE ", Sort::default())), taken);
    assert_eq!(f.refused(|e| folder::rename(e, &id, "STRASSE")), taken);
}

#[test]
fn a_folder_cannot_move_into_itself_or_nowhere() {
    let f = fixture();
    f.folder("Schule/Mathe");
    let (school, maths) = f.look(|r| Ok((folder::resolve(r, "Schule")?, folder::resolve(r, "Schule/Mathe")?)));
    assert_eq!(f.refused(|e| folder::move_to(e, &school, Some(&maths))), Refusal::Cycle { field: "parent_id".into(), name: "Schule".into() });
    assert_eq!(about(&f.refused(|e| folder::move_to(e, &school, Some("weg")))), ("not_found", "parent_id"));
    assert_eq!(about(&f.refused(|e| folder::create(e, Some("weg"), "x", Sort::default()))), ("not_found", "parent_id"));
    // the name is taken where it would go
    f.folder("Mathe");
    assert_eq!(about(&f.refused(|e| folder::move_to(e, &maths, None))), ("name_taken", "name"));
}

#[test]
fn a_folder_that_does_not_exist_is_not_found() {
    let f = fixture();
    let gone = Refusal::not_found("id", "weg");
    assert_eq!(f.refused(|e| folder::rename(e, "weg", "x")), gone);
    assert_eq!(f.refused(|e| folder::move_to(e, "weg", None)), gone);
    assert_eq!(f.refused(|e| folder::set_sort(e, "weg", Sort::default())), gone);
    assert_eq!(f.refused(|e| folder::reorder(e, "weg", Slot::First)), gone);
    assert_eq!(f.refused(|e| folder::delete(e, "weg", true)), gone);
    assert_eq!(refusal(f.ws.try_read(|r| folder::path_of(r, "weg"))), gone);
}

#[test]
fn a_folder_with_content_goes_only_when_told_to() {
    let f = fixture();
    f.folder("Schule/Mathe/Algebra");
    f.folder("Schule/Physik");
    let id = |path: &str| f.look(|r| folder::resolve(r, path));
    let school = id("Schule");
    let kept = f.note(None, "Einkauf", "");
    f.note(Some(&school), "Stundenplan", "");
    f.note(Some(&id("Schule/Mathe/Algebra")), "Binome", "");
    let content = BTreeMap::from([(Table::Folder, 3), (Table::Note, 2)]);
    let refusal = Refusal::NotEmpty { field: "id".into(), name: "Schule".into(), content: content.clone() };
    assert_eq!(f.refused(|e| folder::delete(e, &school, false)), refusal);

    let before = f.everything();
    let step = f.ws.begin_step(Origin::Agent, None, "").unwrap();
    assert_eq!(f.ws.try_edit(&step, |e| folder::delete(e, &school, true)).unwrap(), content);
    assert_eq!(f.look(|r| contents(r, None, Sort::default())).notes[0].id, kept);
    assert_eq!(f.everything().len(), 1);
    // it was one change of one step
    f.ws.undo(&step).unwrap();
    assert_eq!(f.everything(), before);
}

#[test]
fn an_empty_folder_goes_without_asking() {
    let f = fixture();
    let id = f.folder("Schule");
    assert!(f.change(|e| folder::delete(e, &id, false)).is_empty());
    assert!(f.everything().is_empty());
}

/// An edit may hold a cycle until it ends. Nothing may hang on it.
#[test]
fn a_cycle_inside_an_edit_ends_in_a_refusal() {
    let f = fixture();
    let inner = f.folder("Schule/Mathe");
    let school = f.look(|r| folder::resolve(r, "Schule"));
    let refused = f.refused(|e| {
        folder::move_to(e, &school, Some(&inner))?;
        folder::path_of(e, &inner)?;
        folder::delete(e, &school, false)
    });
    assert_eq!(refused.code(), "not_empty");
}

#[test]
fn a_path_names_one_folder() {
    let f = fixture();
    let maths = f.folder("Schule/Mathe");
    for path in ["Schule/Mathe", "schule/MATHE", "/Schule/Mathe/", " Schule / Mathe "] {
        assert_eq!(f.look(|r| folder::resolve(r, path)), maths, "{path}");
    }
    let refused = |path: &str| refusal(f.ws.try_read(|r| folder::resolve(r, path)));
    // the part that is missing, not the whole path
    assert_eq!(refused("Schule/Physik/Optik"), Refusal::not_found("path", "Physik"));
    assert_eq!(refused("Mathe"), Refusal::not_found("path", "Mathe"));
    assert_eq!(refused(" / "), Refusal::invalid("path"));
}

#[test]
fn folders_are_put_in_order_by_hand() {
    let f = fixture();
    let ids = ["a", "b", "c"].map(|name| f.folder(name));
    f.change(|e| folder::reorder(e, &ids[2], Slot::First));
    f.change(|e| folder::reorder(e, &ids[0], Slot::After(&ids[1])));
    assert_eq!(f.names(None, Sort::default()), ["c", "b", "a"]);
    let elsewhere = f.folder("a/x");
    for after in ["weg", &elsewhere] {
        assert_eq!(f.refused(|e| folder::reorder(e, &ids[0], Slot::After(after))), Refusal::not_found("after", after));
    }
}
