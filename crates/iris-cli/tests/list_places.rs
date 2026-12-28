//! The tools of the module `list` for lists and sections, deleting, and the lists as sentences without a model reach them.
//! The other tools are in `list_tools.rs`. Invented examples; now is Wednesday, 2026-11-18, 14:00 in Berlin.

mod workspace_room;

use iris_core::ReplyKind;
use iris_store::lists::{self, item, list, Content, Target};
use serde_json::{json, Value};
use workspace_room::*;

fn add(r: &mut Room, list: &str, section: Option<&str>, titles: &[&str]) {
    let items: Vec<Value> = titles.iter().map(|title| json!({"title": title})).collect();
    let mut args = json!({"list": list, "items": items});
    if let Some(section) = section {
        args["section"] = json!(section);
    }
    assert_eq!(r.call("list.add", args)["ok"], true);
}

fn shopping() -> Room {
    let mut r = room();
    add(&mut r, "Einkauf", None, &["Brot"]);
    add(&mut r, "Einkauf", Some("Rewe"), &["Milch", "Käse"]);
    add(&mut r, "Einkauf", Some("dm"), &["Shampoo"]);
    r
}

fn left(r: &Room) -> Vec<String> {
    r.items().into_iter().map(|(_, title, _)| title).collect()
}

#[test]
fn a_list_is_made_renamed_colored_and_sorted() {
    let mut r = room();
    assert_eq!(r.call("list.create", json!({"list": "Einkauf"})), json!({"ok": true, "list": "Einkauf", "open": 0}));
    // two lists that a sentence could not tell apart are one
    for same in ["einkauf", "Einkaufsliste", "Einkaufszettel"] {
        assert_eq!(r.call("list.create", json!({"list": same})), json!({"ok": false, "error": "name_taken", "at": "list", "name": "Einkauf"}), "{same}");
    }
    r.call("list.create", json!({"list": "Garten"}));
    let taken = r.call("list.update", json!({"list": "Garten", "name": "einkauf"}));
    assert_eq!((&taken["error"], &taken["at"]), (&json!("name_taken"), &json!("name")), "{taken}");
    let same = r.call("list.update", json!({"list": "Garten", "name": "Einkaufsliste"}));
    assert_eq!(same, json!({"ok": false, "error": "name_taken", "at": "name", "name": "Einkauf"}), "nor one that a sentence could not tell apart");
    assert_eq!(r.call("list.update", json!({"list": "Garten", "name": "Gartenliste"}))["list"], "Gartenliste", "its own name may be written another way");
    r.call("list.update", json!({"list": "Gartenliste", "name": "Garten"}));
    let changed = r.call("list.update", json!({"list": "Garten", "name": "Garten & Balkon", "color": "green", "sort_by": "due", "descending": true}));
    assert_eq!(changed, json!({"ok": true, "list": "Garten & Balkon", "was": "Garten", "open": 0, "color": "green", "sorted_by": "due", "descending": true}));
    // another order begins the right way around, and `none` takes the colour away
    let plain = r.call("list.update", json!({"list": "Garten & Balkon", "sort_by": "title", "color": "none"}));
    assert_eq!((&plain["sorted_by"], plain.get("descending"), plain.get("color")), (&json!("title"), None, None));
    assert_eq!(r.call("list.update", json!({"list": "Einkauf"})), json!({"ok": false, "error": "missing_field", "at": "name"}));
}

#[test]
fn sections_are_made_renamed_and_moved() {
    let mut r = shopping();
    assert_eq!(r.call("list.add_section", json!({"list": "Einkauf", "section": "Markt"})), json!({"ok": true, "list": "Einkauf", "sections": ["Rewe", "dm", "Markt"]}));
    let taken = r.call("list.add_section", json!({"list": "Einkauf", "section": "REWE"}));
    assert_eq!((&taken["error"], &taken["at"]), (&json!("name_taken"), &json!("section")), "{taken}");
    let renamed = r.call("list.rename_section", json!({"list": "Einkauf", "section": "markt", "name": "Wochenmarkt"}));
    assert_eq!((&renamed["sections"], &renamed["was"]), (&json!(["Rewe", "dm", "Wochenmarkt"]), &json!("Markt")));
    assert_eq!(r.call("list.move_section", json!({"list": "Einkauf", "section": "dm"}))["sections"], json!(["dm", "Rewe", "Wochenmarkt"]));
    assert_eq!(r.call("list.move_section", json!({"list": "Einkauf", "section": "dm", "after": "Wochenmarkt"}))["sections"], json!(["Rewe", "Wochenmarkt", "dm"]));
    assert_eq!(r.call("list.move_section", json!({"list": "Einkauf", "section": "dm", "after": "dm"})), json!({"ok": false, "error": "invalid", "at": "after"}));
    let missing = r.call("list.rename_section", json!({"list": "Einkauf", "section": "Aldi", "name": "Lidl"}));
    assert_eq!((&missing["error"], &missing["sections"]), (&json!("not_found"), &json!(["Rewe", "Wochenmarkt", "dm"])));
}

/// The items of a section stay on the list, so more of them do not make the yes void. A new name does.
#[test]
fn a_deleted_section_leaves_its_items_on_the_list() {
    let mut r = shopping();
    let asked = r.asks("list.delete_section", json!({"list": "einkauf", "section": "rewe"})).unwrap();
    assert_eq!(Value::Object(asked.shown()), json!({"list": "Einkauf", "section": "Rewe", "items_stay": 2}));
    add(&mut r, "Einkauf", Some("Rewe"), &["Eier"]);
    assert_eq!(r.does(&asked), json!({"ok": true, "list": "Einkauf", "section": "Rewe", "items_stay": 3}));
    assert_eq!(left(&r).len(), 5);
    assert_eq!(r.undo()["ok"], true);
    assert_eq!(r.call("list.lists", json!({}))["lists"][0]["sections"], json!(["Rewe", "dm"]));
    let asked = r.asks("list.delete_section", json!({"list": "Einkauf", "section": "dm"})).unwrap();
    r.call("list.rename_section", json!({"list": "Einkauf", "section": "dm", "name": "Drogerie"}));
    assert_eq!(r.does(&asked)["ok"], false);
}

#[test]
fn a_list_goes_with_everything_on_it_after_a_yes_to_just_that() {
    let mut r = shopping();
    let asked = r.asks("list.delete", json!({"list": "Einkaufszettel"})).unwrap();
    assert_eq!(Value::Object(asked.shown()), json!({"list": "Einkauf", "count": 4, "sections": 2}));
    assert_eq!(r.does(&asked), json!({"ok": true, "list": "Einkauf", "deleted": 4, "sections": 2}));
    assert_eq!(r.call("list.lists", json!({}))["lists"], json!([]));
    assert_eq!(r.undo()["ok"], true);
    assert_eq!(left(&r).len(), 4);
    let asked = r.asks("list.delete", json!({"list": "Einkauf"})).unwrap();
    r.call("list.check", json!({"ids": [r.item("Milch")]}));
    assert_eq!(r.does(&asked), json!({"ok": false, "error": "changed"}));
}

#[test]
fn the_question_before_items_go_names_the_first_ten_and_counts_what_is_below_them() {
    let mut r = room();
    let titles: Vec<String> = (1..=12).map(|n| format!("Ding {n}")).collect();
    add(&mut r, "Umzug", None, &titles.iter().map(String::as_str).collect::<Vec<_>>());
    r.call("list.add", json!({"parent": r.item("Ding 1"), "items": [{"title": "Teil"}]}));
    let asked = Value::Object(r.asks("list.delete_items", json!({"list": "Umzug"})).unwrap().shown());
    assert_eq!((&asked["count"], asked["items"].as_array().map(Vec::len), &asked["more"]), (&json!(13), Some(10), &json!(2)));
    // two may have the same title, so what is said of each stands with it
    let ids = json!({"ids": [r.item("Ding 2"), r.item("Ding 3")]});
    r.call("list.update_item", json!({"id": ids["ids"][0], "quantity": 2, "remark": "blau"}));
    assert_eq!(r.asks("list.delete_items", ids).unwrap().shown()["items"], json!(["2 Ding 2 (blau)", "Ding 3"]));
    // one below another goes with it and is not named twice
    let ids = json!({"ids": [r.item("Teil"), r.item("Ding 1")]});
    let both = r.asks("list.delete_items", ids).unwrap().shown();
    assert_eq!((&both["count"], &both["items"]), (&json!(2), &json!(["Ding 1"])));
}

#[test]
fn only_what_is_done_can_be_cleared_away() {
    let mut r = shopping();
    assert_eq!(r.asks("list.delete_items", json!({"list": "Einkauf", "only_done": true})).unwrap_err(), json!({"ok": true, "deleted": 0}));
    let below = json!({"parent": r.item("Käse"), "items": [{"title": "Reibe"}, {"title": "Messer"}]});
    r.call("list.add", below);
    r.call("list.check", json!({"ids": [r.item("Milch"), r.item("Reibe")]}));
    let asked = r.asks("list.delete_items", json!({"list": "Einkauf", "only_done": true})).unwrap();
    assert_eq!(asked.shown()["items"], json!(["Milch", "Reibe"]));
    r.does(&asked);
    assert_eq!(left(&r), ["Brot", "Käse", "Messer", "Shampoo"]);
}

#[test]
fn a_name_that_fits_two_lists_changes_neither() {
    let mut r = room();
    add(&mut r, "Einkauf Rewe", None, &["Milch"]);
    add(&mut r, "Einkauf Netto", None, &["Brot"]);
    let two = json!({"ok": false, "error": "ambiguous", "at": "list", "choices": ["Einkauf Rewe", "Einkauf Netto"]});
    assert_eq!(r.call("list.show", json!({"list": "Einkauf"})), two);
    assert_eq!(r.call("list.check", json!({"list": "Einkauf"})), two);
    // to add means a new one: nobody said Rewe or Netto
    assert_eq!(r.call("list.add", json!({"list": "Einkauf", "items": [{"title": "Eier"}]}))["list_created"], true);
}

// ---- without a model ---------------------------------------------------------------------------------------

#[test]
fn a_spoken_item_goes_above_the_sections_and_one_in_a_section_is_found() {
    let mut r = shopping();
    r.s.say("Setz Eier auf die Einkaufsliste");
    assert_eq!(left(&r), ["Brot", "Eier", "Milch", "Käse", "Shampoo"]);
    assert_eq!(r.s.say("Hak Milch auf der Einkaufsliste ab").kind, ReplyKind::Done);
    assert!(r.items().contains(&("Einkauf".into(), "Milch".into(), false)));
    let read = r.s.say("Was steht auf der Einkaufsliste?").text;
    assert!(["Brot", "Eier", "Käse", "Shampoo"].iter().all(|title| read.contains(title)) && !read.contains("Milch"), "{read}");
}

/// The question counted them. What came since then was not in it.
#[test]
fn a_spoken_yes_empties_the_list_of_what_the_question_counted() {
    let mut r = shopping();
    let asked = r.s.say("Leere die Einkaufsliste");
    assert_eq!(asked.kind, ReplyKind::Question, "{}", asked.text);
    assert!(asked.text.contains('4'), "{}", asked.text);
    r.by_hand(|e| {
        let id = list::find(e, "Einkauf")?.expect("the list is there").id;
        item::create(e, Target::AboveSections(&id), &Content::titled("Eben erst")).map(drop)
    });
    r.s.say("Ja");
    assert_eq!(left(&r), ["Eben erst"]);
    r.s.say("Rückgängig");
    assert_eq!(left(&r).len(), 5);
}

/// What is named goes at once. What is below it was not named, so the question counts it.
#[test]
fn a_spoken_name_takes_what_is_below_it_only_after_a_yes() {
    let mut r = shopping();
    r.s.say("Lösch Brot und Shampoo");
    assert_eq!(left(&r), ["Milch", "Käse"]);
    let milk = r.item("Milch");
    r.call("list.add", json!({"parent": milk, "items": [{"title": "laktosefrei"}]}));
    let asked = r.s.say("Lösch die Milch");
    assert_eq!(asked.kind, ReplyKind::Question, "{}", asked.text);
    assert!(asked.text.contains("Milch") && asked.text.contains('2'), "{}", asked.text);
    r.s.say("Nein");
    assert_eq!(left(&r).len(), 3);
    r.s.say("Lösch die Milch");
    r.s.say("Ja");
    assert_eq!(left(&r), ["Käse"]);
}

/// What is to take the place lies below what is to go: a yes to deleting that would take both.
#[test]
fn a_swap_does_not_delete_what_takes_the_place() {
    let mut r = shopping();
    let milk = r.item("Milch");
    r.call("list.add", json!({"parent": milk, "items": [{"title": "Hafermilch"}]}));
    let reply = r.s.say("Ersetz Milch durch Hafermilch");
    assert_eq!((reply.kind, reply.text.as_str()), (ReplyKind::Failed, "Hafermilch steht unter Milch. Ich habe nichts geändert."));
    assert_eq!(left(&r).len(), 5);
}

/// By hand, the only item of the list is changed.
fn change(r: &Room, change: impl FnOnce(&mut Content)) {
    r.by_hand(|e| {
        let id = list::find(e, "Einkauf")?.expect("the list is there").id;
        let item = lists::contents(e, &id, &jiff::tz::TimeZone::UTC, None)?.items.remove(0).item;
        item::update(e, &item.id, change)
    });
}

/// What the person may have changed on the only item since the question.
const CHANGES: [fn(&mut Content); 6] = [
    |content| content.title = "Haferflocken".into(),
    |content| content.description = "Die Sorte, die **alle** mögen".into(),
    |content| content.remark = "im Angebot".into(),
    |content| content.quantity = Some(3.0),
    |content| content.priority = 2,
    |content| content.due = Some(lists::Due { date: "2026-11-20".into(), time: None }),
];

/// The yes is for the item as it was: one that says something else by now, or more, stays.
#[test]
fn a_spoken_yes_leaves_what_has_changed_since_the_question() {
    for question in ["Leere die Einkaufsliste", "Lösch die Milch"] {
        for (at, by_hand) in CHANGES.into_iter().enumerate() {
            let mut r = room();
            add(&mut r, "Einkauf", None, &["Hafermilch"]);
            assert_eq!(r.s.say(question).kind, ReplyKind::Question);
            change(&r, by_hand);
            assert!(r.s.say("Ja").text.contains("auf keiner Liste gefunden"), "{question}, {at}");
            assert_eq!(left(&r).len(), 1, "{question}, {at}");
        }
    }
}

#[test]
fn a_yes_to_a_tool_leaves_what_has_changed_since_the_question_too() {
    for (at, by_hand) in CHANGES.into_iter().enumerate() {
        for action in ["list.delete", "list.delete_items"] {
            let mut r = room();
            add(&mut r, "Einkauf", None, &["Hafermilch"]);
            let asked = r.asks(action, json!({"list": "Einkauf"})).unwrap();
            change(&r, by_hand);
            assert_eq!(r.does(&asked), json!({"ok": false, "error": "changed"}), "{action}, {at}");
        }
    }
    // a tag, and what is below the item
    for change in [json!({"add_tags": ["Frühstück"]}), json!({"description": "Die mit dem grünen Deckel"})] {
        for action in ["list.delete", "list.delete_items"] {
            let mut r = room();
            add(&mut r, "Einkauf", None, &["Hafermilch"]);
            r.call("list.add", json!({"parent": r.item("Hafermilch"), "items": [{"title": "Barista"}]}));
            let asked = r.asks(action, json!({"list": "Einkauf"})).unwrap();
            let mut args = change.clone();
            args["id"] = json!(r.item("Barista"));
            assert_eq!(r.call("list.update_item", args)["ok"], true);
            assert_eq!(r.does(&asked), json!({"ok": false, "error": "changed"}), "{action}, {change}");
        }
    }
}

#[test]
fn nothing_is_deleted_that_nobody_was_asked_about() {
    let mut r = shopping();
    for (action, args) in [
        ("list.delete", json!({"list": "Einkauf"})),
        ("list.delete_section", json!({"list": "Einkauf", "section": "Rewe"})),
        ("list.delete_items", json!({"list": "Einkauf"})),
    ] {
        assert_eq!(r.call(action, args), json!({"ok": false, "error": "changed"}), "{action}");
    }
    assert_eq!((left(&r).len(), &r.call("list.lists", json!({}))["lists"][0]["sections"]), (4, &json!(["Rewe", "dm"])));
}

#[test]
fn amounts_and_remarks_are_read_out() {
    let mut r = room();
    r.call("list.add", json!({"list": "Einkauf", "items": [{"title": "Milch", "quantity": 1.5, "unit": "l"}, {"title": "Marmelade", "quantity": 13, "remark": "im Angebot"}]}));
    let read = r.s.say("Was steht auf der Einkaufsliste?").text;
    assert!(read.contains("1,5 l Milch") && read.contains("13 Marmelade") && read.contains("im Angebot"), "{read}");
}
