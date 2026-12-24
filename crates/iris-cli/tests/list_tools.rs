//! The tools of the module `list` that look and that change items, against the real store: what a model sends, what it
//! reads back, and what stands on the lists then. Lists, sections and deleting are in `list_places.rs`. Invented examples;
//! now is Wednesday, 2026-11-18, 14:00 in Berlin.

mod workspace_room;

use iris_core::actions::registry;
use iris_core::ReplyKind;
use iris_store::lists::{item, list, section, Content, Target};
use serde_json::{json, Value};
use workspace_room::*;

/// "Einkauf" with "Brot" above the sections, "Milch" and "Käse" at Rewe and "Shampoo" at dm.
fn shopping() -> Room {
    let mut r = room();
    r.call("list.add", json!({"list": "Einkauf", "items": [{"title": "Brot"}]}));
    r.call("list.add", json!({"list": "Einkauf", "section": "Rewe", "items": [{"title": "Milch", "quantity": 2, "unit": "l"}, {"title": "Käse", "remark": "am Stück"}]}));
    r.call("list.add", json!({"list": "Einkauf", "section": "dm", "items": [{"title": "Shampoo", "quantity": 1.5}]}));
    r
}

fn titles(items: &Value) -> Vec<&str> {
    items.as_array().into_iter().flatten().map(|item| item["title"].as_str().unwrap()).collect()
}

/// (section, title) of everything on the lists.
fn places(r: &Room) -> Vec<(String, String)> {
    iris_cli::lists::all(&r.ws).into_iter().map(|item| (item.section.unwrap_or_default(), item.line.item.content.title)).collect()
}

fn place(section: &str, title: &str) -> (String, String) {
    (section.into(), title.into())
}

fn content(r: &Room, title: &str) -> Content {
    iris_cli::lists::all(&r.ws).into_iter().find(|item| item.line.item.content.title == title).unwrap().line.item.content
}

#[test]
fn a_list_shows_its_sections_and_what_is_known_of_each_item() {
    let mut r = shopping();
    let (bread, milk, cheese, shampoo) = (r.item("Brot"), r.item("Milch"), r.item("Käse"), r.item("Shampoo"));
    let shown = r.call("list.show", json!({"list": "Einkaufsliste"}));
    let sections = json!([
        {"section": "Rewe", "items": [{"id": milk, "title": "Milch", "quantity": 2, "unit": "l"}, {"id": cheese, "title": "Käse", "remark": "am Stück"}]},
        {"section": "dm", "items": [{"id": shampoo, "title": "Shampoo", "quantity": 1.5}]},
    ]);
    assert_eq!(shown, json!({"ok": true, "list": "Einkauf", "open": 4, "items": [{"id": bread, "title": "Brot"}], "sections": sections}));
    r.call("list.check", json!({"ids": [bread, shampoo]}));
    let open = r.call("list.show", json!({"list": "Einkauf"}));
    // an empty section is still a place for something
    assert_eq!((&open["open"], &open["done"], open.get("items"), &open["sections"][1]), (&json!(2), &json!(2), None, &json!({"section": "dm"})));
    let every = r.call("list.show", json!({"list": "Einkauf", "done": true}));
    assert_eq!(every["items"][0], json!({"id": bread, "title": "Brot", "done": true}));
    let missing = r.call("list.show", json!({"list": "Garten"}));
    assert_eq!(missing, json!({"ok": false, "error": "not_found", "at": "list", "value": "Garten", "lists": ["Einkauf"]}));
}

#[test]
fn the_phone_draws_the_list_that_was_shown_or_added_to() {
    let mut r = shopping();
    let open = |title: &str| (title.to_string(), true);
    let drawn = r.drawn("list.add", json!({"list": "Einkauf", "section": "dm", "items": [{"title": "Seife"}]}));
    let items = vec![open("Brot"), open("2 l Milch"), open("Käse (am Stück)"), open("1,5 Shampoo"), open("Seife")];
    assert_eq!(drawn, Some(("Einkauf".to_string(), items.clone())));
    let ids = json!([r.item("Brot")]);
    assert_eq!(r.drawn("list.check", json!({"ids": ids})), None, "ticking off is told in words");
    assert_eq!(r.drawn("list.show", json!({"list": "Einkaufsliste"})), Some(("Einkauf".to_string(), items[1..].to_vec())));
    let every = r.drawn("list.show", json!({"list": "Einkauf", "done": true})).unwrap().1;
    assert_eq!((every.len(), &every[0]), (5, &("Brot".to_string(), false)));
    let milk = r.item("Milch");
    assert_eq!(r.drawn("list.show", json!({"id": milk})), None);
    r.call("list.check", json!({"list": "Einkauf"}));
    assert_eq!(r.drawn("list.show", json!({"list": "Einkauf"})), None, "nothing is left to draw");
}

#[test]
fn a_long_list_comes_in_parts() {
    let mut r = room();
    r.by_hand(|e| {
        let list = list::create(e, "Umzug", "", Default::default())?;
        let cellar = section::create(e, &list, "Keller")?;
        (0..130).try_for_each(|n| item::create(e, if n < 70 { Target::AboveSections(&list) } else { Target::Section(&cellar) }, &Content::titled(&format!("Kiste {n}"))).map(drop))
    });
    let first = r.call("list.show", json!({"list": "Umzug"}));
    let counts = |shown: &Value| (titles(&shown["items"]).len(), titles(&shown["sections"][0]["items"]).len(), shown["more"].as_u64());
    assert_eq!(counts(&first), (70, 30, Some(30)));
    let rest = r.call("list.show", json!({"list": "Umzug", "skip": 100}));
    assert_eq!(counts(&rest), (0, 30, None));
    assert_eq!(rest["sections"][0]["items"][29]["title"], "Kiste 129");
}

#[test]
fn one_item_is_shown_whole_with_what_is_below_it() {
    let mut r = room();
    r.call("list.add", json!({"list": "Schule", "items": [{"title": "Referat", "due_date": "2026-11-24", "due_time": "08:00", "priority": "high"}]}));
    let id = r.item("Referat");
    let below = r.call("list.add", json!({"parent": id, "items": [{"title": "Quellen suchen"}, {"title": "Folien"}]}));
    assert_eq!((&below["parent"], &below["list"], titles(&below["items"])), (&json!(id), &json!("Schule"), vec!["Quellen suchen", "Folien"]));
    let long = "Thema: Moore. ".repeat(10);
    r.call("list.update_item", json!({"id": id, "description": long, "add_tags": ["Bio"]}));
    let one = r.call("list.show", json!({"id": id}));
    assert_eq!((&one["description"], &one["due"], &one["priority"], &one["tags"]), (&json!(long), &json!("2026-11-24T08:00"), &json!("high"), &json!(["Bio"])));
    assert_eq!((&one["list"], titles(&one["items"])), (&json!("Schule"), vec!["Quellen suchen", "Folien"]));
    // in the list the text is cut, and says so
    let row = r.call("list.show", json!({"list": "Schule"}))["items"][0].clone();
    assert_eq!((row["description"].as_str().map(|text| text.chars().count()), &row["description_cut"]), (Some(80), &json!(true)));
}

#[test]
fn all_lists_are_named_with_their_sections_and_what_is_open_or_late() {
    let mut r = shopping();
    r.call("list.add", json!({"list": "Schule", "items": [{"title": "Referat", "due_date": "2026-11-24"}]}));
    r.call("list.check", json!({"ids": [r.item("Brot")]}));
    r.later(8 * 24 * 60 * MINUTE);
    let lists = r.call("list.lists", json!({}));
    assert_eq!(lists, json!({"ok": true, "lists": [
        {"list": "Einkauf", "open": 3, "done": 1, "sections": ["Rewe", "dm"]},
        {"list": "Schule", "open": 1, "overdue": 1},
    ]}));
    assert_eq!(r.call("list.show", json!({"list": "Schule"}))["items"][0]["overdue"], true);
}

#[test]
fn the_search_finds_words_tags_and_both_and_says_where() {
    let mut r = shopping();
    let milk = r.item("Milch");
    r.call("list.update_item", json!({"id": milk, "add_tags": ["#Frühstück"]}));
    let found = r.call("list.search", json!({"query": "milch"}));
    assert_eq!((titles(&found["items"]), &found["items"][0]["list"], &found["items"][0]["section"]), (vec!["Milch"], &json!("Einkauf"), &json!("Rewe")));
    assert_eq!(titles(&r.call("list.search", json!({"tag": "frühstück"}))["items"]), ["Milch"]);
    assert_eq!(titles(&r.call("list.search", json!({"tag": "Frühstück", "query": "milch"}))["items"]), ["Milch"]);
    assert_eq!(r.call("list.search", json!({"tag": "Frühstück", "query": "Brot"})), json!({"ok": true, "items": []}));
    assert_eq!(r.call("list.search", json!({})), json!({"ok": false, "error": "missing_field", "at": "query"}));
    let many: Vec<Value> = (0..20).map(|n| json!({"title": format!("Kerze {n}")})).collect();
    r.call("list.add", json!({"list": "Feier", "items": many}));
    r.call("list.add", json!({"list": "Feier", "items": [{"title": "Kerze rot"}, {"title": "Kerze blau"}]}));
    let many = r.call("list.search", json!({"query": "Kerze"}));
    assert_eq!((titles(&many["items"]).len(), &many["more"]), (20, &json!(2)));
}

#[test]
fn items_go_to_the_list_and_section_of_the_call_which_are_made_when_missing() {
    let mut r = room();
    let first = r.call("list.add", json!({"list": "Einkauf", "section": "Rewe", "items": [{"title": "Milch"}]}));
    assert_eq!(first, json!({"ok": true, "list": "Einkauf", "section": "Rewe", "items": [{"id": r.item("Milch"), "title": "Milch"}], "list_created": true, "section_created": true}));
    // "Einkaufszettel" is the same list, and a section is found however it is written
    let second = r.call("list.add", json!({"list": "Einkaufszettel", "section": "rewe", "items": [{"title": "Eier"}]}));
    assert_eq!((&second["list"], &second["section"], second.get("list_created"), second.get("section_created")), (&json!("Einkauf"), &json!("Rewe"), None, None));
    assert_eq!(places(&r), [place("Rewe", "Milch"), place("Rewe", "Eier")]);
}

#[test]
fn what_is_open_there_already_is_named_and_not_added_twice() {
    let mut r = shopping();
    let milk = r.item("Milch");
    let again = r.call("list.add", json!({"list": "Einkauf", "items": [{"title": "milch"}, {"title": "Eier"}]}));
    assert_eq!((titles(&again["items"]), &again["already"]), (vec!["Eier"], &json!([{"id": milk, "title": "Milch", "quantity": 2, "unit": "l", "section": "Rewe"}])));
    // the same at another shop is another item, and one that is ticked off is needed anew
    r.call("list.add", json!({"list": "Einkauf", "section": "dm", "items": [{"title": "Milch"}]}));
    r.call("list.check", json!({"ids": [milk]}));
    let anew = r.call("list.add", json!({"list": "Einkauf", "section": "Rewe", "items": [{"title": "Milch"}]}));
    assert_eq!((titles(&anew["items"]), anew.get("already")), (vec!["Milch"], None));
}

#[test]
fn a_call_with_a_wrong_item_adds_none_and_names_it() {
    let mut r = room();
    let wrong = r.call("list.add", json!({"list": "Schule", "items": [{"title": "Mathe"}, {"title": "Referat", "due_time": "08:00"}]}));
    assert_eq!(wrong, json!({"ok": false, "error": "missing_field", "at": "items[1].due_date"}));
    assert_eq!(r.call("list.lists", json!({})), json!({"ok": true, "lists": []}), "not even the list");
}

/// Twenty items with every field as long as it may be.
#[test]
fn a_call_at_all_its_limits_is_carried_out() {
    let long = |n: usize, max: usize| format!("{n:02}{}", "ü".repeat(max - 2));
    let items: Vec<Value> = (0..20)
        .map(|n| json!({"title": long(n, 60), "quantity": 999999.5, "unit": long(n, 20), "remark": long(n, 40), "due_date": "2026-11-20", "due_time": "18:30", "priority": "medium"}))
        .collect();
    let args = json!({"list": long(0, 80), "section": long(1, 80), "items": items});
    let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
    let mut r = room();
    let now = jiff::Timestamp::from_millisecond(r.s.host.0.lock().unwrap().now_ms).unwrap().in_tz("Europe/Berlin").unwrap();
    let checked = registry().check_call("list_add", &args.to_string(), &all, &now).unwrap();
    let done = r.does(&checked);
    assert_eq!((&done["ok"], done["items"].as_array().map(Vec::len)), (&json!(true), Some(20)), "{done}");
    assert_eq!(content(&r, &long(19, 60)).remark, long(19, 40));
}

/// "Alles für die Feier": more than one call holds, for two shops, in one request.
#[test]
fn thirty_items_of_one_request_go_back_together() {
    let mut r = shopping();
    let step = r.step();
    let items = |from: usize, to: usize| (from..to).map(|n| json!({"title": format!("Ding {n}")})).collect::<Vec<_>>();
    for (section, items) in [("Rewe", items(0, 15)), ("Metro", items(15, 30))] {
        assert_eq!(r.act(step, "list.add", json!({"list": "Einkauf", "section": section, "items": items}))["ok"], true);
    }
    assert_eq!(places(&r).len(), 34);
    assert_eq!(r.undo()["ok"], true);
    assert_eq!(places(&r), [place("", "Brot"), place("Rewe", "Milch"), place("Rewe", "Käse"), place("dm", "Shampoo")]);
    assert_eq!(r.call("list.lists", json!({}))["lists"][0]["sections"], json!(["Rewe", "dm"]), "the new section went too");
}

#[test]
fn an_item_is_changed_in_what_the_call_names_and_nothing_else() {
    let mut r = shopping();
    let milk = r.item("Milch");
    let changed = r.call("list.update_item", json!({"id": milk, "title": "Hafermilch", "quantity": 3, "due_date": "2026-11-20", "priority": "low"}));
    assert_eq!(changed, json!({"ok": true, "id": milk, "title": "Hafermilch", "was": "Milch", "quantity": 3, "unit": "l", "due": "2026-11-20", "priority": "low", "list": "Einkauf", "section": "Rewe"}));
    // a time goes with the day it has, a new day keeps the time
    assert_eq!(r.call("list.update_item", json!({"id": milk, "due_time": "17:00"}))["due"], "2026-11-20T17:00");
    assert_eq!(r.call("list.update_item", json!({"id": milk, "due_date": "2026-11-21"}))["due"], "2026-11-21T17:00");
    let emptied = r.call("list.update_item", json!({"id": milk, "clear": ["quantity", "unit", "due_time"], "remark": "die im Tetrapak"}));
    assert_eq!((emptied.get("quantity"), emptied.get("unit"), &emptied["due"], &emptied["remark"]), (None, None, &json!("2026-11-21"), &json!("die im Tetrapak")));
    for (args, refused) in [
        (json!({"id": milk}), json!({"ok": false, "error": "missing_field", "at": "title"})),
        (json!({"id": milk, "clear": ["unit", "title"]}), json!({"ok": false, "error": "choice", "at": "clear[1]"})),
        (json!({"id": "zzzz", "title": "x"}), json!({"ok": false, "error": "not_found", "at": "id", "value": "zzzz"})),
        (json!({"id": r.item("Brot"), "due_time": "08:00"}), json!({"ok": false, "error": "missing_field", "at": "due_date"})),
    ] {
        assert_eq!(r.call("list.update_item", args), refused);
    }
}

#[test]
fn tags_follow_the_rules_of_notes_and_go_with_the_rest_of_the_call_or_not_at_all() {
    let mut r = shopping();
    let milk = r.item("Milch");
    let tagged = r.call("list.update_item", json!({"id": milk, "add_tags": ["#Frühstück", "Kühlschrank"]}));
    assert_eq!((&tagged["tags"], &tagged["new_tags"]), (&json!(["Frühstück", "Kühlschrank"]), &json!(["Frühstück", "Kühlschrank"])));
    let other = r.call("list.update_item", json!({"id": r.item("Käse"), "add_tags": ["frühstück"]}));
    assert_eq!((&other["tags"], other.get("new_tags")), (&json!(["Frühstück"]), None));
    let wrong = r.call("list.update_item", json!({"id": milk, "title": "Butter", "remove_tags": ["gibt es nicht"]}));
    assert_eq!((&wrong["error"], &wrong["at"]), (&json!("not_found"), &json!("remove_tags[0]")));
    assert_eq!(content(&r, "Milch").title, "Milch", "all of a call or nothing");
    // the tools for tags count the items, and give a tag its colour
    assert_eq!(r.call("tag.list", json!({}))["tags"][0], json!({"tag": "Frühstück", "items": 2}));
    let colored = r.call("tag.rename", json!({"tag": "Frühstück", "color": "green"}));
    assert_eq!((&colored["ok"], &colored["tag"], &colored["color"]), (&json!(true), &json!("Frühstück"), &json!("green")), "{colored}");
}

#[test]
fn items_are_ticked_off_and_opened_again_alone_or_by_their_place() {
    let mut r = shopping();
    let below = r.item("Käse");
    r.call("list.add", json!({"parent": below, "items": [{"title": "Reibe"}]}));
    let done = r.call("list.check", json!({"ids": [below, below]}));
    assert_eq!((&done["done"], titles(&done["items"]).len()), (&json!(true), 2), "what is below goes along, and each counts once: {done}");
    assert_eq!(r.call("list.check", json!({"ids": [below]}))["items"], json!([]), "it is done already");
    let shop = r.call("list.check", json!({"list": "Einkauf", "section": "rewe"}));
    assert_eq!((&shop["section"], titles(&shop["items"])), (&json!("Rewe"), vec!["Milch"]));
    r.call("list.check", json!({"list": "Einkauf"}));
    assert!(r.items().iter().all(|(_, _, open)| !open));
    let open = r.call("list.check", json!({"list": "Einkauf", "done": false}));
    assert_eq!((titles(&open["items"]).len(), r.items().iter().filter(|(_, _, open)| *open).count()), (5, 5));
    assert_eq!(r.call("list.check", json!({"ids": [below, "zzzz"]})), json!({"ok": false, "error": "not_found", "at": "ids[1]", "value": "zzzz"}));
    assert!(r.items().iter().all(|(_, _, open)| *open), "all of a call or nothing");
}

#[test]
fn a_moved_item_goes_where_the_call_says_and_no_place_is_made_for_it() {
    let mut r = shopping();
    let (bread, milk, cheese, shampoo) = (r.item("Brot"), r.item("Milch"), r.item("Käse"), r.item("Shampoo"));
    let moved = r.call("list.move_item", json!({"ids": [bread, shampoo], "section": "Rewe"}));
    assert_eq!((&moved["list"], &moved["section"], titles(&moved["items"])), (&json!("Einkauf"), &json!("Rewe"), vec!["Brot", "Shampoo"]));
    assert_eq!(r.call("list.move_item", json!({"ids": [milk], "section": "Aldi"})), json!({"ok": false, "error": "not_found", "at": "section", "value": "Aldi", "list": "Einkauf", "sections": ["Rewe", "dm"]}));
    let no_list = r.call("list.move_item", json!({"ids": [milk], "list": "Vorrat"}));
    assert_eq!((&no_list["error"], &no_list["at"], &no_list["lists"]), (&json!("not_found"), &json!("list"), &json!(["Einkauf"])));
    // in the order of the call, behind one item or to the top
    r.call("list.move_item", json!({"ids": [shampoo, bread], "after": milk}));
    let order = |r: &Room| places(r).into_iter().map(|(_, title)| title).collect::<Vec<_>>();
    assert_eq!(order(&r), ["Milch", "Shampoo", "Brot", "Käse"]);
    r.call("list.move_item", json!({"ids": [cheese], "first": true}));
    assert_eq!(order(&r), ["Käse", "Milch", "Shampoo", "Brot"]);
    let up = r.call("list.move_item", json!({"ids": [bread], "no_section": true}));
    assert_eq!((up.get("section"), places(&r)[0].clone()), (None, place("", "Brot")));
    // below another one, but not below itself
    let below = r.call("list.move_item", json!({"ids": [milk], "parent": cheese}));
    assert_eq!(below["parent"], json!(cheese));
    let round = r.call("list.move_item", json!({"ids": [cheese], "parent": milk}));
    assert_eq!(round, json!({"ok": false, "error": "cycle", "at": "parent", "name": "Käse"}));
    assert_eq!(r.call("list.move_item", json!({"ids": [milk]}))["error"], "missing_field");
}

/// A section of the same name takes the item on the other list too, and the order given by hand in a sorted list is kept,
/// but the result says that nobody sees it.
#[test]
fn an_item_keeps_its_section_by_name_and_a_sorted_list_says_so() {
    let mut r = shopping();
    r.call("list.add", json!({"list": "Vorrat", "section": "rewe", "items": [{"title": "Mehl"}]}));
    let (milk, shampoo) = (r.item("Milch"), r.item("Shampoo"));
    let moved = r.call("list.move_item", json!({"ids": [milk, shampoo], "list": "Vorrat"}));
    assert_eq!((&moved["list"], &moved["items"][0]["section"], moved["items"][1].get("section")), (&json!("Vorrat"), &json!("rewe"), None), "{moved}");
    r.call("list.update", json!({"list": "Vorrat", "sort_by": "title"}));
    assert_eq!(r.call("list.move_item", json!({"ids": [milk], "first": true}))["sorted_by"], "title");
}

#[test]
fn without_a_workspace_every_tool_says_so() {
    let mut r = room();
    r.s.engine = iris_skills::engine(r.s.host.clone(), r.s.store.clone()).unwrap();
    for (action, args) in [("list.lists", json!({})), ("list.add", json!({"list": "Einkauf", "items": [{"title": "Milch"}]})), ("list.check", json!({"list": "Einkauf"}))] {
        assert_eq!(r.call(action, args), json!({"ok": false, "error": "unavailable"}), "{action}");
    }
    assert_eq!(r.asks("list.delete", json!({"list": "Einkauf"})).unwrap_err()["error"], "unavailable");
    let said = r.s.say("Setz Milch auf die Einkaufsliste");
    assert_eq!((said.kind, said.error), (ReplyKind::Failed, Some("unavailable")), "{}", said.text);
}
