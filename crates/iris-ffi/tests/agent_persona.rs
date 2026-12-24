//! Who speaks is chosen by the app: `personas` says what there is, and `agent_turn` takes the choice. A choice an update
//! has taken away never costs an answer. Through the boundary, with a fake phone and a fake model; invented examples.

mod common;

use common::*;
use iris_ffi::{personas, IrisCore};
use serde_json::{json, Value};

fn menu(lang: &str) -> Value {
    serde_json::from_str(&personas(lang.into())).unwrap()
}

/// A request with this `persona`; `null` stands for an app that sends none.
fn ask(core: &IrisCore, words: &str, persona: Value) -> Value {
    let model = json!({"provider": {"kind": "open_router"}, "model": "std", "private": false});
    let mut request = json!({"text": words, "lang": "de", "online": true, "settings": {"mode": "only_ai", "tier": "auto", "models": {"standard": model}}});
    if !persona.is_null() {
        request["persona"] = persona;
    }
    serde_json::from_str(&core.agent_turn(request.to_string())).unwrap()
}

/// The system instruction of the model's request number `n`.
fn instruction(fake: &Fake, n: usize) -> String {
    fake.0.lock().unwrap().requests[n]["messages"][0]["content"].as_str().unwrap().to_string()
}

/// What the menu shows as sent to the model for a choice, put together from `personas` alone as the app does it.
fn shown(menu: &Value, id: &str, address: &str, step_of: impl Fn(&Value) -> usize) -> String {
    let pack = menu["personas"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap();
    let mut lines = vec![pack["text"].as_str().unwrap()];
    for dial in pack["dials"].as_array().unwrap() {
        lines.push(dial["steps"][step_of(dial)]["text"].as_str().unwrap());
    }
    lines.push(menu["addresses"][address].as_str().unwrap());
    lines.retain(|l| !l.is_empty());
    lines.join("\n")
}

fn default_step(dial: &Value) -> usize {
    dial["default"].as_u64().unwrap() as usize
}

#[test]
fn the_menu_gets_all_it_shows_in_the_users_language() {
    for lang in ["de", "en", "fr"] {
        let menu = menu(lang);
        let packs = menu["personas"].as_array().unwrap();
        assert!(packs.iter().any(|p| p["id"] == menu["standard"]), "{lang}");
        assert_ne!(menu["addresses"]["informal"], menu["addresses"]["formal"], "{lang}");
        for p in packs {
            assert!(["informal", "formal"].contains(&p["address"].as_str().unwrap()));
            assert!(!p["name"].as_str().unwrap().is_empty() && !p["text"].as_str().unwrap().is_empty());
            assert!(p["tokens_max"].as_u64().unwrap() > 0);
            for d in p["dials"].as_array().unwrap() {
                assert!(d["steps"][default_step(d)].is_object(), "{d}");
                for s in d["steps"].as_array().unwrap() {
                    assert!(["label", "about", "text"].iter().all(|f| s[f].is_string()), "{s}");
                }
            }
        }
    }
    assert_ne!(menu("de")["personas"][0]["text"], menu("en")["personas"][0]["text"]);
    assert_eq!(menu("fr"), menu("en"), "a language no pack speaks gets English");
}

/// "Text ansehen" in the app is exactly what the model reads.
#[test]
fn what_the_menu_shows_is_what_the_model_reads() {
    let menu = menu("de");
    let cases = [
        (Value::Null, shown(&menu, "iris", "informal", default_step)),
        (json!({"id": "iris", "address": "formal", "dials": {"self_will": 2, "humor": 0, "verbosity": 2}}), shown(&menu, "iris", "formal", |d| if d["id"] == "humor" { 0 } else { 2 })),
        (json!({"id": "tilvar", "dials": {"formality": 0}}), shown(&menu, "tilvar", "formal", |_| 0)),
    ];
    for (persona, shown) in cases {
        let (core, fake) = setup(vec![(200, text("Es ist 14 Uhr."))]);
        let r = ask(&core, "Wie spät ist es", persona.clone());
        assert_eq!((&r["kind"], r.get("persona_fallback")), (&json!("answer"), None), "{r}");
        assert!(instruction(&fake, 0).starts_with(&format!("{shown}\n\n")), "{persona}");
    }
}

#[test]
fn a_choice_that_is_gone_falls_back_and_the_app_is_told() {
    let standard = shown(&menu("de"), "iris", "informal", default_step);
    for (persona, fell_back) in [
        (json!({"id": "juno", "address": "formal", "dials": {"tempo": 1}}), json!([{"what": "persona", "id": "juno"}])),
        (json!({"id": "iris", "dials": {"tempo": 1, "humor": 7}}), json!([{"what": "step", "id": "humor"}, {"what": "dial", "id": "tempo"}])),
        (json!("iris"), json!([{"what": "persona"}])),
    ] {
        let (core, fake) = setup(vec![(200, text("Es ist 14 Uhr."))]);
        let r = ask(&core, "Wie spät ist es", persona);
        assert_eq!((&r["kind"], &r["text"], &r["persona_fallback"]), (&json!("answer"), &json!("Es ist 14 Uhr."), &fell_back), "{r}");
        assert!(instruction(&fake, 0).starts_with(&standard));
    }
}

/// The question was asked by Tilvar. Meanwhile the user chose Iris: the answer to the question is still his.
#[test]
fn an_open_question_goes_on_as_who_asked_it() {
    for yes in [true, false] {
        let question = calls(&[("notification_reply", json!({"message": "Bin gleich da.", "from": "Alex"}))]);
        let (core, fake) = setup(vec![(200, question), (200, text("Es ist 14 Uhr.")), (200, text("Erledigt."))]);
        let q = ask(&core, "Antworte Alex, dass ich gleich da bin", json!({"id": "tilvar"}));
        assert_eq!(q["kind"], "confirm", "{q}");
        ask(&core, "Wie spät ist es", json!({"id": "iris"}));
        assert_eq!(decide(&core, q["id"].as_str().unwrap(), yes)["kind"], "answer");
        assert_ne!(instruction(&fake, 1), instruction(&fake, 0));
        assert_eq!(instruction(&fake, 2), instruction(&fake, 0), "yes: {yes}");
    }
}

/// The most stubborn character with the least words: sending still waits for the user.
#[test]
fn no_choice_takes_a_confirmation_away() {
    let menu = menu("de");
    for p in menu["personas"].as_array().unwrap() {
        let dials: serde_json::Map<String, Value> = p["dials"].as_array().unwrap().iter().map(|d| (d["id"].as_str().unwrap().into(), json!(d["steps"].as_array().unwrap().len() - 1))).collect();
        let (core, fake) = setup(vec![(200, calls(&[("notification_reply", json!({"message": "Ja", "from": "Alex"}))]))]);
        let r = ask(&core, "Antworte Alex mit Ja", json!({"id": p["id"], "dials": dials}));
        assert_eq!(r["kind"], "confirm", "{r}");
        assert!(fake.0.lock().unwrap().replies.is_empty());
    }
}
