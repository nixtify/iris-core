//! Deleting without a model when two items have the same title: they may differ in their amount, remark, section or list, so
//! the question says what tells them apart, and none goes that was not meant. Invented examples; now is Wednesday,
//! 2026-11-18, 14:00 in Berlin.

mod workspace_room;

use iris_core::ReplyKind;
use serde_json::{json, Value};
use workspace_room::*;

/// (list, section, title and the rest) of each item, on lists of their own names.
fn with(items: &[(&str, &str, Value)]) -> Room {
    let mut r = room();
    for (list, section, item) in items {
        let mut args = json!({"list": list, "items": [item]});
        if !section.is_empty() {
            args["section"] = json!(section);
        }
        assert_eq!(r.call("list.add", args)["ok"], true);
    }
    r
}

/// Milk of the title `title`, twice: two litres at Rewe, and one without lactose at dm.
fn milk(title: &str) -> Room {
    with(&[("Einkauf", "Rewe", json!({"title": title, "quantity": 2, "unit": "l"})), ("Einkauf", "dm", json!({"title": title, "remark": "laktosefrei"}))])
}

/// Where what is left stands.
fn left(r: &Room) -> Vec<(String, String)> {
    iris_cli::lists::all(&r.ws).into_iter().map(|item| (item.list, item.section.unwrap_or_default())).collect()
}

fn at(section: &str) -> (String, String) {
    ("Einkauf".into(), section.into())
}

fn asks(r: &mut Room, say: &str, question: &str) {
    let reply = r.s.say(say);
    assert_eq!((reply.kind, reply.text.as_str()), (ReplyKind::Question, question), "{say}");
}

#[test]
fn the_question_says_what_tells_them_apart() {
    let mut r = milk("Milch");
    asks(&mut r, "Lösch die Milch", "Welchen Eintrag meinst du: 2 l Milch (Rewe) und Milch (laktosefrei, dm)?");
    assert_eq!(left(&r).len(), 2);
    let mut r = milk("Hafermilch");
    asks(&mut r, "Lösch die Milch", "Welchen Eintrag meinst du: 2 l Hafermilch (Rewe) und Hafermilch (laktosefrei, dm)?");
    // the name alone is still both of them
    asks(&mut r, "Hafermilch", "Welchen Eintrag meinst du: 2 l Hafermilch (Rewe) und Hafermilch (laktosefrei, dm)?");
    assert_eq!(left(&r).len(), 2);
}

#[test]
fn an_answer_takes_the_one_it_can_only_mean() {
    for (answer, stays) in [
        ("Die laktosefreie", vec![at("Rewe")]),
        ("Milch laktosefrei", vec![at("Rewe")]),
        ("Die von dm", vec![at("Rewe")]),
        ("Rewe", vec![at("dm")]),
        ("Die 2 l Milch", vec![at("dm")]),
        ("Beide", vec![]),
        ("Rewe und dm", vec![]),
        ("Die laktosefreie bleibt", vec![at("Rewe"), at("dm")]),
        ("Nicht die laktosefreie", vec![at("Rewe"), at("dm")]),
        ("Nein", vec![at("Rewe"), at("dm")]),
    ] {
        let mut r = milk("Milch");
        r.s.say("Lösch die Milch");
        let said = r.s.say(answer).text;
        assert_eq!(left(&r), stays, "{answer}: {said}");
    }
}

#[test]
fn the_same_title_on_two_lists_is_asked_about_by_the_list() {
    let mut r = with(&[("Einkauf", "", json!({"title": "Kerzen"})), ("Feier", "", json!({"title": "Kerzen"}))]);
    r.later(11 * MINUTE);
    asks(&mut r, "Lösch die Kerzen", "Welchen Eintrag meinst du: Kerzen (Einkauf) und Kerzen (Feier)?");
    r.s.say("Die auf der Einkaufsliste");
    assert_eq!(left(&r), [("Feier".to_string(), String::new())]);
}

#[test]
fn a_day_and_a_description_tell_them_apart_too() {
    let mut r = with(&[("Schule", "", json!({"title": "Referat", "due_date": "2026-11-20"})), ("Schule", "", json!({"title": "Referat halten"}))]);
    let id = r.item("Referat halten");
    r.call("list.update_item", json!({"id": id, "title": "Referat", "description": "Thema: Moore"}));
    let reply = r.s.say("Lösch das Referat").text;
    assert!(reply.contains("Freitag") && reply.contains("Referat (Thema: Moore)"), "{reply}");
}

/// Two that only differ in what no word of the question could say go together or not at all.
#[test]
fn what_no_word_tells_apart_needs_a_yes() {
    let twice = |second: Value| with(&[("Einkauf", "", json!({"title": "Milch", "remark": "bio"})), ("Einkauf", "", second)]);
    let mut r = twice(json!({"title": "Hafermilch", "remark": "bio", "priority": "high"}));
    let id = r.item("Hafermilch");
    r.call("list.update_item", json!({"id": id, "title": "Milch"}));
    asks(&mut r, "Lösch die Milch", "Wirklich Milch und Milch löschen? Das sind 2 Einträge.");
    r.s.say("Nein");
    assert_eq!(left(&r).len(), 2);
    // the same in everything: nothing is lost when both go
    r.call("list.update_item", json!({"id": id, "clear": ["priority"]}));
    assert_eq!(r.s.say("Lösch die Milch").kind, ReplyKind::Done);
    assert_eq!(left(&r), []);
}

#[test]
fn a_list_called_as_it_was_said_goes_before_one_that_means_the_same() {
    let mut r = room();
    r.by_hand(|e| ["Einkaufszettel", "Einkaufsliste"].iter().try_for_each(|name| iris_store::lists::list::create(e, name, "", Default::default()).map(drop)));
    r.s.say("Setz Milch auf die Einkaufsliste");
    r.s.say("Setz Brot auf den Einkaufszettel");
    let mut lists = left(&r).into_iter().map(|(list, _)| list).collect::<Vec<_>>();
    lists.sort();
    assert_eq!(lists, ["Einkaufsliste", "Einkaufszettel"]);
}
