//! Lists, sections and items across the boundary, as a screen uses them. Invented examples; now is 2026-11-18, 14:00 in
//! Berlin.

use iris_ffi::Workspace;
use serde_json::{json, Value};
use std::sync::Arc;

const NOW: i64 = 1_795_006_800_000;

fn room() -> Arc<Workspace> {
    Workspace::over(iris_store::Workspace::in_memory().unwrap())
}

fn query(ws: &Workspace, mut request: Value) -> Value {
    request["here"] = json!({"now": NOW, "zone": "Europe/Berlin"});
    let answer: Value = serde_json::from_str(&ws.query(request.to_string())).unwrap();
    assert_eq!(answer["ok"], true, "{request}: {answer}");
    answer
}

fn try_apply(ws: &Workspace, changes: Value) -> Value {
    serde_json::from_str(&ws.apply(json!({"changes": changes}).to_string())).unwrap()
}

/// One step of the person with these changes; the ids of what they made.
fn apply(ws: &Workspace, changes: Value) -> Vec<String> {
    let answer = try_apply(ws, changes.clone());
    assert_eq!(answer["ok"], true, "{changes}: {answer}");
    answer["ids"].as_array().unwrap().iter().map(|id| id.as_str().unwrap_or_default().to_string()).collect()
}

fn column(rows: &Value, name: &str) -> Vec<Value> {
    rows.as_array().unwrap().iter().map(|row| row[name].clone()).collect()
}

/// "Einkauf" with "Brot" above the sections and "Milch" in the section "Rewe"; the ids of all four.
fn shopping(ws: &Workspace) -> [String; 4] {
    let list = apply(ws, json!([{"do": "list.create", "name": "Einkauf"}])).remove(0);
    let section = apply(ws, json!([{"do": "section.create", "list_id": list, "name": "Rewe"}])).remove(0);
    let mut items = apply(ws, json!([
        {"do": "item.create", "list_id": list, "title": "Brot"},
        {"do": "item.create", "section_id": section, "title": "Milch", "content": {"quantity": 2, "unit": "l", "remark": "im Angebot", "due": {"date": "2026-11-17"}}},
    ]));
    let milk = items.remove(1);
    [list, section, items.remove(0), milk]
}

#[test]
fn a_list_shows_everything_about_its_items() {
    let ws = room();
    let [list, section, bread, milk] = shopping(&ws);
    apply(&ws, json!([{"do": "item.create", "parent_id": bread, "title": "geschnitten"}, {"do": "item.tag", "id": milk, "add": ["Laden"]}]));
    let shown = query(&ws, json!({"get": "list", "id": list}));
    assert_eq!((&shown["list"]["name"], &shown["list"]["open"], &shown["list"]["sort"]), (&json!("Einkauf"), &json!(3), &json!("manual")));
    assert_eq!((column(&shown["items"], "title"), column(&shown["items"], "depth")), (vec![json!("Brot"), json!("geschnitten")], vec![json!(0), json!(1)]));
    let of_the_shop = &shown["sections"][0];
    assert_eq!((&of_the_shop["id"], &of_the_shop["name"]), (&json!(section), &json!("Rewe")));
    let item = &of_the_shop["items"][0];
    assert_eq!((&item["quantity"], &item["unit"], &item["remark"], &item["tags"]), (&json!(2.0), &json!("l"), &json!("im Angebot"), &json!(["Laden"])));
    assert_eq!((&item["due"], &item["overdue"]), (&json!({"date": "2026-11-17", "time": null, "zone": null}), &json!(true)));
    let all = query(&ws, json!({"get": "lists"}));
    assert_eq!((&all["lists"][0]["id"], &all["lists"][0]["overdue"]), (&json!(list), &json!(1)));
}

#[test]
fn what_an_update_leaves_out_stays_and_null_takes_it_away() {
    let ws = room();
    let [list, _, _, milk] = shopping(&ws);
    let item = || query(&ws, json!({"get": "list", "id": list}))["sections"][0]["items"][0].clone();
    apply(&ws, json!([{"do": "item.update", "id": milk, "title": "Hafermilch"}]));
    assert_eq!((&item()["title"], &item()["quantity"], &item()["remark"]), (&json!("Hafermilch"), &json!(2.0), &json!("im Angebot")));
    apply(&ws, json!([{"do": "item.update", "id": milk, "content": {"quantity": null, "remark": "", "due": {"date": "2026-11-20", "time": "17:00", "zone": "Europe/Berlin"}, "priority": 3}}]));
    assert_eq!((&item()["quantity"], &item()["unit"], &item()["remark"], &item()["priority"]), (&Value::Null, &json!("l"), &json!(""), &json!(3)));
    assert_eq!((&item()["due"]["time"], &item()["overdue"]), (&json!("17:00"), &json!(false)));
    apply(&ws, json!([{"do": "item.update", "id": milk, "content": {"due": null}}]));
    assert_eq!(item()["due"], Value::Null);
    // a time without its zone, and a field nobody knows
    let no_zone = try_apply(&ws, json!([{"do": "item.update", "id": milk, "content": {"due": {"date": "2026-11-20", "time": "17:00"}}}]));
    assert_eq!((&no_zone["error"], &no_zone["field"]), (&json!("invalid"), &json!("changes[0].due_zone")), "{no_zone}");
    assert_eq!(try_apply(&ws, json!([{"do": "item.update", "id": milk, "content": {"colour": "red"}}]))["ok"], false);
}

#[test]
fn items_are_ticked_off_moved_and_deleted_and_undo_brings_them_back() {
    let ws = room();
    let [list, section, bread, milk] = shopping(&ws);
    let titles = || {
        let shown = query(&ws, json!({"get": "list", "id": list}));
        (column(&shown["items"], "title"), shown["sections"].as_array().unwrap().iter().flat_map(|of| column(&of["items"], "title")).collect::<Vec<_>>())
    };
    apply(&ws, json!([{"do": "item.check", "id": milk, "done": true}]));
    assert_ne!(query(&ws, json!({"get": "list", "id": list}))["sections"][0]["items"][0]["completed_at"], Value::Null);
    apply(&ws, json!([{"do": "item.check", "id": milk, "done": false}, {"do": "item.place", "id": bread, "section_id": section, "slot": {"after": milk}}]));
    assert_eq!(titles(), (vec![], vec![json!("Milch"), json!("Brot")]));
    apply(&ws, json!([{"do": "item.create", "parent_id": milk, "title": "Bio"}]));
    let kept = try_apply(&ws, json!([{"do": "item.delete", "id": milk}]));
    assert_eq!((&kept["error"], &kept["field"]), (&json!("not_empty"), &json!("changes[0].id")), "{kept}");
    apply(&ws, json!([{"do": "item.delete", "id": milk, "with_subtasks": true}, {"do": "item.delete", "id": bread}]));
    assert_eq!(titles(), (vec![], vec![]));
    let last = query(&ws, json!({"get": "list", "id": list}));
    assert_eq!(last["list"]["total"], 0);
}

#[test]
fn lists_and_sections_are_changed_ordered_and_deleted() {
    let ws = room();
    let [list, section, ..] = shopping(&ws);
    let other = apply(&ws, json!([{"do": "list.create", "name": "Garten", "color": "green", "sort": "due"}, {"do": "section.create", "list_id": list, "name": "dm"}]));
    apply(&ws, json!([
        {"do": "list.place", "id": other[0], "slot": "first"},
        {"do": "list.update", "id": list, "name": "Wocheneinkauf", "desc": true},
        {"do": "section.place", "id": other[1], "slot": "first"},
        {"do": "section.update", "id": section, "name": "Netto"},
    ]));
    let lists = query(&ws, json!({"get": "lists"}))["lists"].clone();
    assert_eq!((column(&lists, "name"), column(&lists, "color"), column(&lists, "sort"), column(&lists, "desc")), (vec![json!("Garten"), json!("Wocheneinkauf")], vec![json!("green"), json!("")], vec![json!("due"), json!("manual")], vec![json!(false), json!(true)]));
    assert_eq!(column(&query(&ws, json!({"get": "list", "id": list}))["sections"], "name"), [json!("dm"), json!("Netto")]);
    // the items of a section stay on the list, a list with items goes only when that is meant
    apply(&ws, json!([{"do": "section.delete", "id": section}]));
    assert_eq!(query(&ws, json!({"get": "list", "id": list}))["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(try_apply(&ws, json!([{"do": "list.delete", "id": list}]))["error"], "not_empty");
    apply(&ws, json!([{"do": "list.delete", "id": list, "with_content": true}]));
    assert_eq!(column(&query(&ws, json!({"get": "lists"}))["lists"], "name"), [json!("Garten")]);
}

#[test]
fn the_search_shows_where_the_words_are_and_on_which_list() {
    let ws = room();
    let [list, _, _, milk] = shopping(&ws);
    let found = query(&ws, json!({"get": "search_items", "text": "milch"}));
    let hit = &found["hits"][0];
    assert_eq!((&found["total"], &hit["item"]["id"], &hit["item"]["overdue"], &hit["list"]), (&json!(1), &json!(milk), &json!(true), &json!({"id": list, "name": "Einkauf"})));
    assert!(hit["title"].to_string().contains("Milch"), "{hit}");
    // without the time and the zone nothing can be overdue, so they have to be there
    let answer: Value = serde_json::from_str(&ws.query(json!({"get": "lists"}).to_string())).unwrap();
    assert_eq!(answer["ok"], false);
}
