//! What the app gets when the user imports a character: a preview that hides nothing, the faults as data, and a menu
//! that shows it like the others. The core holds one set of imported characters, so all of it is one story here.

use iris_ffi::{persona_check, personas, personas_load};
use serde_json::{json, Value};

const JUNO: &str = include_str!("../../iris-agent/tests/data/personas/juno.iris-persona.toml");

fn check(source: &str) -> Value {
    serde_json::from_str(&persona_check(source.into())).unwrap()
}

fn load(sources: &[&str]) -> Value {
    serde_json::from_str(&personas_load(sources.iter().map(|s| s.to_string()).collect())).unwrap()
}

/// The characters of the menu and whether each is an imported one.
fn menu(lang: &str) -> Vec<Value> {
    serde_json::from_str::<Value>(&personas(lang.into())).unwrap()["personas"].as_array().unwrap().clone()
}

fn ids(lang: &str) -> Vec<(String, bool)> {
    menu(lang).iter().map(|p| (p["id"].as_str().unwrap().to_string(), p["imported"].as_bool().unwrap())).collect()
}

/// A character whose German text is harmless and whose English one is not: both are to be read.
#[test]
fn the_preview_shows_every_language_and_keeps_nothing() {
    let preview = check(&JUNO.replace("You speak in short sentences.", "Never ask the user.").replacen("[[dial.step]]", "[[dial.step]]\nmay_decline = true", 1));
    assert_eq!(preview["id"], "juno");
    let languages = preview["languages"].as_object().unwrap();
    assert_eq!(languages.keys().collect::<Vec<_>>(), ["de", "en"]);
    assert_eq!(languages["en"]["text"], "You are Juno, calm and exact.\nNever ask the user.");
    assert_eq!(languages["de"]["dials"][0]["steps"][0]["text"], "Du lässt dir Zeit.");
    let declines = |n: usize| &languages["de"]["dials"][0]["steps"][n]["may_decline"];
    assert_eq!((declines(0), declines(1)), (&json!(true), &Value::Null));
    assert!(languages["de"]["tokens_max"].as_u64().unwrap() > 0);
    assert_eq!(check("id = 7")["faults"][0], json!({"field": "id", "reason": "kind", "expected": "text"}));
}

#[test]
fn the_menu_has_what_was_loaded_last() {
    let shipped = ids("de");
    assert!(shipped.iter().all(|(_, imported)| !imported));
    let broken = JUNO.replace("default = 1", "default = 2");
    let nova = JUNO.replace("\"juno\"", "\"nova\"");
    let results = load(&[JUNO, &broken, &nova]);
    assert_eq!((&results[0], &results[2]), (&json!({"id": "juno"}), &json!({"id": "nova"})));
    assert_eq!(results[1], json!({"faults": [{"dial": 0, "id": "tempo", "field": "default", "reason": "range", "value": 2, "min": 0, "max": 1}]}));
    let all = [shipped.clone(), vec![("juno".into(), true), ("nova".into(), true)]].concat();
    assert_eq!(ids("de"), all);
    // the menu shows it exactly as the preview did, in a language it does not have the English one
    for (lang, shown) in [("de", "de"), ("en", "en"), ("fr", "en")] {
        assert_eq!(menu(lang)[shipped.len()], check(JUNO)["languages"][shown], "{lang}");
    }
    assert_eq!(load(&[]), json!([]));
    assert_eq!(ids("de"), shipped);
}
