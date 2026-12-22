use super::*;

/// Two lists, "Einkauf" with the sections "Markt" and "Bäcker" and "Party" with "MARKT".
struct Two {
    f: Fixture,
    shopping: String,
    market: String,
    baker: String,
    party: String,
    party_market: String,
}

fn two() -> Two {
    let f = fixture();
    let (shopping, party) = (f.list("Einkauf"), f.list("Party"));
    let (market, baker) = (f.section(&shopping, "Markt"), f.section(&shopping, "Bäcker"));
    let party_market = f.section(&party, "MARKT");
    Two { f, shopping, market, baker, party, party_market }
}

#[test]
fn another_list_with_the_same_section_takes_the_item_there() {
    let Two { f, shopping, market, party, party_market, .. } = two();
    let cake = f.item(Target::Section(&market), "Kuchen");
    let flour = f.item(Target::Item(&cake), "Mehl");
    f.item(Target::Item(&flour), "Type 405");
    f.undone(|e| item::move_to(e, &cake, Target::List(&party)));
    f.change(|e| item::move_to(e, &cake, Target::List(&party)));
    assert_eq!(f.picture(&party), ["MARKT", "- Kuchen", "-- Mehl", "--- Type 405"]);
    assert_eq!(f.picture(&shopping), ["Markt", "Bäcker"]);
    assert_eq!(f.get(&cake).section_id, Some(party_market));
}

#[test]
fn another_list_without_that_section_takes_the_item_above_all() {
    let Two { f, shopping, baker, party, .. } = two();
    let bread = f.item(Target::Section(&baker), "Brot");
    f.change(|e| item::move_to(e, &bread, Target::List(&party)));
    assert_eq!(f.picture(&party), ["- Brot", "MARKT"]);
    // no section was added for it
    assert_eq!(f.look(|r| section::all(r, &party)).len(), 1);
    assert_eq!(f.picture(&shopping), ["Markt", "Bäcker"]);
}

#[test]
fn a_section_that_was_named_has_to_be_there() {
    let Two { f, shopping, market, baker, party, party_market } = two();
    let bread = f.item(Target::Section(&market), "Brot");
    assert_eq!(f.refused(|e| section::resolve(e, &party, "Bäcker")), Refusal::not_found("section", "Bäcker"));
    assert_eq!(f.look(|r| section::resolve(r, &party, " markt ")).id, party_market);
    assert_eq!(f.refused(|e| item::move_to(e, &bread, Target::Section("weg"))), Refusal::not_found("section_id", "weg"));
    assert_eq!(f.refused(|e| item::move_to(e, &bread, Target::List("weg"))), Refusal::not_found("list_id", "weg"));
    assert_eq!(f.refused(|e| item::move_to(e, &bread, Target::AboveSections("weg"))), Refusal::not_found("list_id", "weg"));
    assert_eq!(f.refused(|e| item::move_to(e, &bread, Target::Item("weg"))), Refusal::not_found("parent_id", "weg"));
    // one of the same list, and one of another: the item goes to that list
    f.change(|e| item::move_to(e, &bread, Target::Section(&baker)));
    assert_eq!(f.picture(&shopping), ["Markt", "Bäcker", "- Brot"]);
    f.change(|e| item::move_to(e, &bread, Target::Section(&party_market)));
    assert_eq!(f.picture(&party), ["MARKT", "- Brot"]);
    f.change(|e| item::move_to(e, &bread, Target::AboveSections(&party)));
    assert_eq!(f.picture(&party), ["- Brot", "MARKT"]);
}

#[test]
fn a_subtask_that_moves_alone_comes_to_the_top() {
    let Two { f, shopping, market, party, .. } = two();
    let cake = f.item(Target::Section(&market), "Kuchen");
    let flour = f.item(Target::Item(&cake), "Mehl");
    f.item(Target::Item(&flour), "Type 405");
    // in another list, in the section its parent was in
    f.undone(|e| item::move_to(e, &flour, Target::List(&party)));
    f.change(|e| item::move_to(e, &flour, Target::List(&party)));
    assert_eq!(f.picture(&party), ["MARKT", "- Mehl", "-- Type 405"]);
    assert_eq!(f.picture(&shopping), ["Markt", "- Kuchen", "Bäcker"]);
    // back below another item, and then up within its own list
    f.change(|e| item::move_to(e, &flour, Target::Item(&cake)));
    assert_eq!(f.picture(&shopping), ["Markt", "- Kuchen", "-- Mehl", "--- Type 405", "Bäcker"]);
    assert_eq!(f.get(&flour).section_id, None);
    f.change(|e| item::move_to(e, &flour, Target::List(&shopping)));
    assert_eq!(f.picture(&shopping), ["Markt", "- Kuchen", "- Mehl", "-- Type 405", "Bäcker"]);
}

#[test]
fn an_item_cannot_go_below_itself() {
    let Two { f, shopping, .. } = two();
    let cake = f.item(Target::List(&shopping), "Kuchen");
    let flour = f.item(Target::Item(&cake), "Mehl");
    let kind = f.item(Target::Item(&flour), "Type 405");
    for below in [&cake, &flour, &kind] {
        assert_eq!(f.refused(|e| item::move_to(e, &cake, Target::Item(below))), Refusal::Cycle { field: "parent_id".into(), name: "Kuchen".into() });
    }
    // the same when more follows in the edit, which still sees the cycle
    f.refused(|e| {
        item::move_to(e, &cake, Target::Item(&kind))?;
        item::complete(e, &flour)?;
        item::reopen(e, &flour)
    });
}

#[test]
fn an_item_that_is_there_already_stays_where_it_is() {
    let Two { f, shopping, market, .. } = two();
    let first = f.item(Target::Section(&market), "Brot");
    f.item(Target::Section(&market), "Milch");
    for target in [Target::Section(&market), Target::List(&shopping)] {
        let (step, out) = f.step(|e| item::move_to(e, &first, target));
        out.unwrap();
        assert!(f.ws.step(&step).is_err(), "{target:?} changed something");
    }
}

#[test]
fn items_have_an_order_among_their_siblings() {
    let Two { f, shopping, market, .. } = two();
    let ids: Vec<String> = ["a", "b", "c"].iter().map(|title| f.item(Target::Section(&market), title)).collect();
    f.change(|e| item::reorder(e, &ids[0], Slot::After(&ids[1])));
    f.change(|e| item::reorder(e, &ids[2], Slot::First));
    assert_eq!(f.picture(&shopping), ["Markt", "- c", "- b", "- a", "Bäcker"]);
    let elsewhere = f.item(Target::List(&shopping), "d");
    assert_eq!(f.refused(|e| item::reorder(e, &ids[0], Slot::After(&elsewhere))), Refusal::not_found("after", &elsewhere));
}
