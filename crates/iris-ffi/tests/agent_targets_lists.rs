//! Deleting items and lists through the whole tool loop: the question names what is really there, and the yes counts for
//! that and nothing else. As `agent_targets.rs` has it for messages and reminders; more of the list tools is in
//! `iris-cli`'s `list_tools.rs`. Invented examples.

mod common;

use common::*;
use iris_ffi::{IrisCore, Workspace};
use iris_store::lists::list::{self, List};
use iris_store::lists::{item, Content, Target};
use iris_store::refusal::Result;
use iris_store::workspace::Edit;
use serde_json::{json, Value};
use std::sync::Arc;

const SHOPPING: [(&str, &[&str]); 2] = [("Einkaufsliste", &["Hafermilch", "Brot"]), ("Baumarkt", &["Schrauben"])];

struct Room {
    core: Arc<IrisCore>,
    fake: Fake,
    ws: Arc<Workspace>,
    asked: Value,
}

/// The model makes the call `name` with these lists there. `Room::asked` is what the app gets.
fn call(lists: &[(&str, &[&str])], name: &str, args: impl FnOnce(&Workspace) -> Value) -> Room {
    let (core, fake) = setup(Vec::new());
    let ws = with_lists(&core, lists);
    let args = args(&ws);
    let before = titles(&ws);
    fake.replies(vec![calls(&[(name, args)]), text("Gut.")]);
    let asked = say(&core, "Lösch das", &[]);
    assert_eq!(titles(&ws), before, "nothing is deleted before the yes: {asked}");
    Room { core, fake, ws, asked }
}

fn titles(ws: &Workspace) -> Vec<String> {
    items(ws).into_iter().map(|(_, _, title)| title).collect()
}

fn list_called(e: &Edit, name: &str) -> Result<List> {
    Ok(list::all(e)?.into_iter().find(|list| list.name == name).expect("the list is there"))
}

fn put(e: &mut Edit, on: &str, title: &str) -> Result<()> {
    let list = list_called(e, on)?;
    item::create(e, Target::AboveSections(&list.id), &Content { title: title.into(), ..Content::default() }).map(drop)
}

impl Room {
    /// The user is asked with exactly `args`.
    fn asks(&self, args: Value) {
        assert_eq!((&self.asked["kind"], &self.asked["args"]), (&json!("confirm"), &args), "{}", self.asked);
    }

    /// The user agrees; what the model reads then.
    fn yes(&self) -> Value {
        self.fake.replies(vec![text("Gut.")]);
        yes(&self.core);
        self.told()
    }

    fn told(&self) -> Value {
        told(&self.fake)
    }
}

#[test]
fn an_item_is_asked_about_with_its_whole_name() {
    let room = call(&SHOPPING, "list_delete_items", |ws| json!({"ids": [item_id(ws, "Hafermilch").1]}));
    room.asks(json!({"ids": [item_id(&room.ws, "Hafermilch").1], "count": 1, "items": ["Hafermilch"]}));
    assert_eq!(room.yes(), json!({"ok": true, "deleted": 1, "items": ["Hafermilch"]}));
    assert_eq!(titles(&room.ws), ["Brot", "Schrauben"]);
}

type Change = fn(&mut Edit, &str) -> Result<()>;

/// What happens to the item while the question is open, and what the model reads after the yes.
#[test]
fn the_yes_deletes_the_item_of_the_question_or_none() {
    let cases: [(Change, &str); 5] = [
        (|e, id| item::delete(e, &[id], true).map(drop), "not_found"),
        (|e, id| item::update(e, id, |content| content.title = "Hafermilch, 2 Liter".into()), "changed"),
        (|e, id| item::complete(e, id).map(drop), "changed"),
        (|e, id| item::create(e, Target::Item(id), &Content { title: "Bio".into(), ..Content::default() }).map(drop), "changed"),
        (
            |e, id| {
                let other = list_called(e, "Baumarkt")?.id;
                item::move_to(e, id, Target::AboveSections(&other))
            },
            "changed",
        ),
    ];
    for (change, error) in cases {
        let room = call(&SHOPPING, "list_delete_items", |ws| json!({"ids": [item_id(ws, "Hafermilch").1]}));
        let id = item_id(&room.ws, "Hafermilch").0;
        by_hand(&room.ws, |e| {
            change(e, &id)?;
            // another one that fits the words better changes nothing
            put(e, "Einkaufsliste", "Milch")
        });
        let before = titles(&room.ws);
        assert_eq!(room.yes(), json!({"ok": false, "error": error}));
        assert_eq!(titles(&room.ws), before);
    }
}

#[test]
fn emptying_a_list_names_the_real_one_says_how_many_and_spares_a_later_item() {
    for said in ["Einkaufsliste", "einkauf"] {
        let room = call(&SHOPPING, "list_delete_items", |ws| {
            // what is ticked off goes too, so it counts
            let bread = item_id(ws, "Brot").0;
            by_hand(ws, |e| item::complete(e, &bread).map(drop));
            json!({"list": said})
        });
        room.asks(json!({"list": "Einkaufsliste", "count": 2, "items": ["Hafermilch", "Brot"]}));
        by_hand(&room.ws, |e| put(e, "Einkaufsliste", "Eier"));
        assert_eq!(room.yes(), json!({"ok": true, "list": "Einkaufsliste", "deleted": 2, "items": ["Hafermilch", "Brot"]}), "{said}");
        assert_eq!(titles(&room.ws), ["Eier", "Schrauben"]);
    }
    // an item that has changed since then stays, and the model can say so
    let room = call(&SHOPPING, "list_delete_items", |_| json!({"list": "Einkaufsliste"}));
    let bread = item_id(&room.ws, "Brot").0;
    by_hand(&room.ws, |e| item::update(e, &bread, |content| content.title = "Vollkornbrot".into()));
    let told = room.yes();
    assert_eq!((&told["deleted"], &told["changed_meanwhile"]), (&json!(1), &json!(1)), "{told}");
    assert_eq!(titles(&room.ws), ["Vollkornbrot", "Schrauben"]);
}

#[test]
fn a_whole_list_goes_only_as_the_question_said() {
    let room = call(&SHOPPING, "list_delete", |_| json!({"list": "einkauf"}));
    room.asks(json!({"list": "Einkaufsliste", "count": 2}));
    assert_eq!(room.yes(), json!({"ok": true, "list": "Einkaufsliste", "deleted": 2}));
    assert_eq!(titles(&room.ws), ["Schrauben"]);
    let room = call(&SHOPPING, "list_delete", |_| json!({"list": "einkauf"}));
    by_hand(&room.ws, |e| put(e, "Einkaufsliste", "Eier"));
    assert_eq!(room.yes(), json!({"ok": false, "error": "changed"}));
    assert_eq!(titles(&room.ws), ["Hafermilch", "Brot", "Eier", "Schrauben"]);
}

/// Nobody is asked, nothing is done, and the model reads what there is instead.
#[test]
fn nobody_is_asked_about_what_does_not_exist_or_could_be_two() {
    let lists: [(&str, &[&str]); 2] = [("Einkauf Rewe", &["Milch"]), ("Einkauf Netto", &["Brot"])];
    let names = json!(["Einkauf Rewe", "Einkauf Netto"]);
    for (args, result) in [
        (json!({"list": "Garten"}), json!({"ok": false, "error": "not_found", "at": "list", "value": "Garten", "lists": names})),
        (json!({"list": "Einkauf"}), json!({"ok": false, "error": "ambiguous", "at": "list", "choices": names})),
        (json!({"ids": ["zzzz"]}), json!({"ok": false, "error": "not_found", "at": "ids[0]", "value": "zzzz"})),
        (json!({"list": "Einkauf Rewe", "only_done": true}), json!({"ok": true, "deleted": 0})),
    ] {
        let room = call(&lists, "list_delete_items", |_| args);
        assert_eq!((&room.asked["kind"], room.asked["done"].as_array().map(Vec::len), open(&room.core).len()), (&json!("answer"), Some(0), 0), "{}", room.asked);
        assert_eq!(room.told(), result);
    }
    let room = call(&lists, "list_delete_items", |_| json!({"list": "Einkauf Netto"}));
    room.asks(json!({"list": "Einkauf Netto", "count": 1, "items": ["Brot"]}));
}
