use super::*;
use crate::text::NameFault;

fn names(f: &Fixture) -> Vec<String> {
    f.look(list::all).into_iter().map(|list| list.name).collect()
}

#[test]
fn a_list_is_created_and_changed() {
    let f = fixture();
    let sort = Sort { by: SortBy::Due, desc: true };
    let id = f.change(|e| list::create(e, "  Einkauf ", "teal", sort));
    let made = f.look(|r| list::find(r, "EINKAUF")).unwrap();
    assert_eq!((made.id.as_str(), made.name.as_str(), made.color.as_str(), made.sort), (id.as_str(), "Einkauf", "teal", sort));
    f.change(|e| list::rename(e, &id, "einkauf"));
    f.change(|e| list::set_color(e, &id, ""));
    f.change(|e| list::set_sort(e, &id, Sort::default()));
    let changed = f.look(|r| list::find(r, "Einkauf")).unwrap();
    assert_eq!((changed.name.as_str(), changed.color.as_str(), changed.sort), ("einkauf", "", Sort::default()));
    assert_eq!(f.look(|r| list::find(r, "Einkäufe")), None);
    f.undone(|e| list::set_sort(e, &id, sort));
}

#[test]
fn every_order_has_a_name_the_schema_knows() {
    let f = fixture();
    for name in ["manual", "due", "priority", "title", "created"] {
        let sort = Sort { by: SortBy::from_name(name).unwrap(), desc: false };
        assert_eq!(sort.by.name(), name);
        let id = f.change(|e| list::create(e, name, "", sort));
        assert_eq!(f.contents(&id).list.sort, sort);
    }
    assert_eq!(SortBy::from_name("modified"), None);
}

#[test]
fn a_name_or_a_colour_that_does_not_fit_is_refused() {
    let f = fixture();
    let id = f.list("Einkauf");
    f.list("Schule");
    let section = f.section(&id, "Markt");
    f.section(&id, "Bäcker");
    let long = "ü".repeat(81);
    for (name, fault) in [(" ", NameFault::Empty), ("a\nb", NameFault::ControlCharacter), (&long, NameFault::TooLong { max: 80 })] {
        let refusal = Refusal::name("name", fault);
        assert_eq!(f.refused(|e| list::create(e, name, "", Sort::default())), refusal);
        assert_eq!(f.refused(|e| list::rename(e, &id, name)), refusal);
        assert_eq!(f.refused(|e| section::create(e, &id, name)), refusal);
        assert_eq!(f.refused(|e| section::rename(e, &section, name)), refusal);
    }
    let taken = |name: &str| Refusal::NameTaken { field: "name".into(), name: name.into() };
    assert_eq!(f.refused(|e| list::create(e, "SCHULE", "", Sort::default())), taken("SCHULE"));
    assert_eq!(f.refused(|e| list::rename(e, &id, "schule")), taken("schule"));
    assert_eq!(f.refused(|e| section::create(e, &id, "markt")), taken("markt"));
    assert_eq!(f.refused(|e| section::rename(e, &section, "BÄCKER")), taken("BÄCKER"));
    assert_eq!(f.refused(|e| list::create(e, "Neu", "#00ff00", Sort::default())), Refusal::invalid("color"));
    assert_eq!(f.refused(|e| list::set_color(e, &id, "Grün")), Refusal::invalid("color"));
    // another list may have a section of the same name
    let other = f.list("Drogerie");
    f.section(&other, "Markt");
}

#[test]
fn lists_and_sections_have_an_order() {
    let f = fixture();
    let ids: Vec<String> = ["a", "b", "c"].iter().map(|name| f.list(name)).collect();
    f.change(|e| list::reorder(e, &ids[2], Slot::First));
    f.change(|e| list::reorder(e, &ids[0], Slot::Last));
    assert_eq!(names(&f), ["c", "b", "a"]);
    let sections: Vec<String> = ["1", "2", "3"].iter().map(|name| f.section(&ids[0], name)).collect();
    f.change(|e| section::reorder(e, &sections[0], Slot::After(&sections[1])));
    assert_eq!(f.picture(&ids[0]), ["2", "1", "3"]);
    let elsewhere = f.section(&ids[1], "1");
    assert_eq!(f.refused(|e| section::reorder(e, &sections[0], Slot::After(&elsewhere))), Refusal::not_found("after", &elsewhere));
}

#[test]
fn a_list_says_how_many_items_it_has() {
    let f = fixture();
    let id = f.list("Schule");
    let parent = f.item(Target::List(&id), "Referat");
    let done = f.item(Target::Item(&parent), "Quellen");
    f.item(Target::Item(&parent), "Folien");
    f.change(|e| item::complete(e, &done));
    f.list("leer");
    let counts: Vec<(usize, usize)> = f.look(list::all).iter().map(|list| (list.open, list.total)).collect();
    assert_eq!(counts, [(2, 3), (0, 0)]);
}

#[test]
fn a_list_with_items_is_only_deleted_when_told_so() {
    let f = fixture();
    let id = f.list("Einkauf");
    let other = f.list("Schule");
    f.item(Target::List(&other), "Heft");
    let market = f.section(&id, "Markt");
    let parent = f.item(Target::Section(&market), "Kuchen");
    let child = f.item(Target::Item(&parent), "Mehl");
    f.item(Target::Item(&child), "Type 405");
    f.change(|e| item::complete(e, &parent));
    let content = BTreeMap::from([(Table::Task, 3)]);
    assert_eq!(f.refused(|e| list::delete(e, &id, false)), Refusal::NotEmpty { field: "id".into(), name: "Einkauf".into(), content });
    f.undone(|e| list::delete(e, &id, true));
    let gone = f.change(|e| list::delete(e, &id, true));
    assert_eq!(gone, BTreeMap::from([(Table::Task, 3), (Table::Section, 1)]));
    assert_eq!(names(&f), ["Schule"]);
    assert_eq!(f.picture(&other), ["- Heft"]);
}

#[test]
fn a_list_without_items_goes_at_once() {
    let f = fixture();
    let id = f.list("Einkauf");
    f.section(&id, "Markt");
    assert_eq!(f.change(|e| list::delete(e, &id, false)), BTreeMap::from([(Table::Section, 1)]));
    assert!(f.everything().is_empty());
}

#[test]
fn a_deleted_section_leaves_its_items() {
    let f = fixture();
    let id = f.list("Einkauf");
    let market = f.section(&id, "Markt");
    f.item(Target::List(&id), "Brot");
    for title in ["Käse", "Milch", "Eier"] {
        f.item(Target::Section(&market), title);
    }
    let last = f.item(Target::Section(&market), "Kuchen");
    f.item(Target::Item(&last), "Mehl");
    f.undone(|e| section::delete(e, &market));
    assert_eq!(f.change(|e| section::delete(e, &market)), 4);
    assert_eq!(f.picture(&id), ["- Brot", "- Käse", "- Milch", "- Eier", "- Kuchen", "-- Mehl"]);
}

#[test]
fn what_does_not_exist_is_named() {
    let f = fixture();
    let missing = Refusal::not_found("id", "weg");
    assert_eq!(f.refused(|e| list::rename(e, "weg", "x")), missing);
    assert_eq!(f.refused(|e| list::set_color(e, "weg", "red")), missing);
    assert_eq!(f.refused(|e| list::set_sort(e, "weg", Sort::default())), missing);
    assert_eq!(f.refused(|e| list::reorder(e, "weg", Slot::First)), missing);
    assert_eq!(f.refused(|e| list::delete(e, "weg", true)), missing);
    assert_eq!(f.refused(|e| section::rename(e, "weg", "x")), missing);
    assert_eq!(f.refused(|e| section::reorder(e, "weg", Slot::First)), missing);
    assert_eq!(f.refused(|e| section::delete(e, "weg")), missing);
    let no_list = Refusal::not_found("list_id", "weg");
    assert_eq!(f.refused(|e| section::create(e, "weg", "x")), no_list);
    assert_eq!(f.refused(|e| section::all(e, "weg")), no_list);
    assert_eq!(f.refused(|e| contents(e, "weg", &TimeZone::UTC, None)), no_list);
}
