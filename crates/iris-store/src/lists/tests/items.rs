use super::*;
use crate::tags::{self, Owner};

fn shopping(n: usize) -> Vec<Content> {
    (0..n).map(|n| Content { quantity: Some(n as f64 + 1.0), ..Content::titled(&format!("Artikel {n}")) }).collect()
}

#[test]
fn many_items_come_in_their_order_and_go_with_one_undo() {
    let f = fixture();
    let list = f.list("Einkauf");
    let market = f.section(&list, "Markt");
    f.item(Target::Section(&market), "Brot");
    f.undone(|e| item::create_all(e, Target::Section(&market), &shopping(30)));
    let ids = f.change(|e| item::create_all(e, Target::Section(&market), &shopping(30)));
    assert_eq!(ids.len(), 30);
    let expected: Vec<String> = ["Markt".to_string(), "- Brot".to_string()].into_iter().chain((0..30).map(|n| format!("- Artikel {n}"))).collect();
    assert_eq!(f.picture(&list), expected);
    assert_eq!(f.get(&ids[14]).content.title, "Artikel 14");
}

#[test]
fn one_bad_item_stops_all_and_is_named_by_its_number() {
    let f = fixture();
    let list = f.list("Einkauf");
    let mut items = shopping(30);
    items[14].unit = "ü".repeat(21);
    let refusal = f.refused(|e| item::create_all(e, Target::List(&list), &items));
    assert_eq!((refusal.code(), refusal.field()), ("invalid", "items[14].unit"));
    // one the schema refuses, and one that points nowhere
    items = shopping(3);
    items[2].priority = 9;
    assert_eq!(f.refused(|e| item::create_all(e, Target::List(&list), &items)), Refusal::invalid("items[2].priority"));
    items = shopping(3);
    items[0].place_id = Some("weg".into());
    assert_eq!(f.refused(|e| item::create_all(e, Target::List(&list), &items)), Refusal::not_found("items[0].place_id", ""));
    // a wrong target is no item's fault
    assert_eq!(f.refused(|e| item::create_all(e, Target::Section("weg"), &shopping(3))), Refusal::not_found("section_id", "weg"));
    assert_eq!(f.change(|e| item::create_all(e, Target::List(&list), &[])), [""; 0]);
}

#[test]
fn done_goes_down_and_open_goes_up() {
    let f = fixture();
    let list = f.list("Schule");
    let talk = f.item(Target::List(&list), "Referat");
    let slides = f.item(Target::Item(&talk), "Folien");
    let pictures = f.item(Target::Item(&slides), "Bilder");
    let sources = f.item(Target::Item(&talk), "Quellen");
    f.item(Target::List(&list), "Vokabeln");

    assert_eq!(f.change(|e| item::complete(e, &sources)), std::slice::from_ref(&sources));
    let early = f.get(&sources).completed_at;
    // what was done before keeps its time
    assert_eq!(f.change(|e| item::complete(e, &talk)), [talk.clone(), slides.clone(), pictures.clone()]);
    assert_eq!(f.picture(&list), ["- x Referat", "-- x Folien", "--- x Bilder", "-- x Quellen", "- Vokabeln"]);
    assert_eq!(f.get(&sources).completed_at, early);
    assert_eq!(f.get(&talk).completed_at, Some(f.now.load(Ordering::Relaxed)));

    assert_eq!(f.change(|e| item::reopen(e, &pictures)), [pictures.clone(), slides.clone(), talk.clone()]);
    assert_eq!(f.picture(&list), ["- Referat", "-- Folien", "--- Bilder", "-- x Quellen", "- Vokabeln"]);
    f.undone(|e| item::complete(e, &talk));
    // a second time there is nothing to do
    assert_eq!(f.change(|e| item::reopen(e, &pictures)), [""; 0]);
}

#[test]
fn an_open_subtask_opens_what_is_above_it() {
    let f = fixture();
    let list = f.list("Schule");
    let talk = f.item(Target::List(&list), "Referat");
    let slides = f.item(Target::Item(&talk), "Folien");
    f.change(|e| item::complete(e, &talk));
    f.item(Target::Item(&slides), "Bilder");
    assert_eq!(f.picture(&list), ["- Referat", "-- Folien", "--- Bilder"]);

    f.change(|e| item::complete(e, &talk));
    let open = f.item(Target::List(&list), "Quellen");
    let done = f.item(Target::List(&list), "Thema");
    f.change(|e| item::complete(e, &done));
    f.change(|e| item::move_to(e, &done, Target::Item(&talk)));
    assert!(f.get(&talk).completed_at.is_some());
    f.change(|e| item::move_to(e, &open, Target::Item(&talk)));
    assert_eq!(f.picture(&list), ["- Referat", "-- x Folien", "--- x Bilder", "-- x Thema", "-- Quellen"]);
}

#[test]
fn items_are_deleted_together_or_not_at_all() {
    let f = fixture();
    let list = f.list("Einkauf");
    let cake = f.item(Target::List(&list), "Kuchen");
    let flour = f.item(Target::Item(&cake), "Mehl");
    f.item(Target::Item(&cake), "Eier");
    let milk = f.item(Target::List(&list), "Milch");
    f.change(|e| tags::add(e, Owner::Task, &milk, "Bio"));

    let refusal = f.refused(|e| item::delete(e, &[&milk, &cake], false));
    assert_eq!(refusal, Refusal::NotEmpty { field: "ids[1]".into(), name: "Kuchen".into(), content: BTreeMap::from([(Table::Task, 2)]) });
    // a subtask that is named goes because it is named
    let refusal = f.refused(|e| item::delete(e, &[&flour, &cake], false));
    assert_eq!(refusal, Refusal::NotEmpty { field: "ids[1]".into(), name: "Kuchen".into(), content: BTreeMap::from([(Table::Task, 1)]) });
    assert_eq!(f.refused(|e| item::delete(e, &[&milk, "weg"], true)), Refusal::not_found("ids[1]", "weg"));
    f.undone(|e| item::delete(e, &[&milk, &cake], true));

    // in any order, and one named twice counts once
    assert_eq!(f.change(|e| item::delete(e, &[&cake, &flour, &cake], true)), 3);
    assert_eq!(f.picture(&list), ["- Milch"]);
    assert_eq!(f.change(|e| item::delete(e, &[&milk], false)), 1);
    assert_eq!(f.look(tags::all).len(), 1);
}

#[test]
fn a_whole_branch_goes_in_whatever_order_it_is_named() {
    let f = fixture();
    let list = f.list("Einkauf");
    let cake = f.item(Target::List(&list), "Kuchen");
    let flour = f.item(Target::Item(&cake), "Mehl");
    let kind = f.item(Target::Item(&flour), "Type 405");
    for ids in [[&cake, &flour, &kind], [&kind, &flour, &cake], [&flour, &cake, &kind]] {
        f.undone(|e| item::delete(e, &ids.map(String::as_str), false));
    }
    f.undone(|e| item::delete(e, &[&cake], true));
}

#[test]
fn an_item_that_does_not_exist_is_named() {
    let f = fixture();
    let missing = Refusal::not_found("id", "weg");
    assert_eq!(f.refused(|e| item::get(e, "weg")), missing);
    assert_eq!(f.refused(|e| item::update(e, "weg", |_| {})), missing);
    assert_eq!(f.refused(|e| item::move_to(e, "weg", Target::List("weg"))), missing);
    assert_eq!(f.refused(|e| item::reorder(e, "weg", Slot::First)), missing);
    assert_eq!(f.refused(|e| item::complete(e, "weg")), missing);
    assert_eq!(f.refused(|e| item::reopen(e, "weg")), missing);
}
