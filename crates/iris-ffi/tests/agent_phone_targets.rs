//! The targets of the phone's own actions ("Only what was confirmed" in docs/AI_INTEGRATION.md). The core cannot look them
//! up, so it must bring the name to the question and to the phone as the model wrote it, and a choice the phone offers
//! must come back as it was offered. Through the whole tool loop, with a fake phone and a fake model. Invented examples.

mod common;

use common::*;
use iris_ffi::IrisCore;
use serde_json::{json, Value};

fn turn(core: &IrisCore, text: &str) -> Value {
    let model = json!({"provider": {"kind": "open_router"}, "model": "m", "private": false});
    let request = json!({
        "text": text,
        "lang": "de",
        "online": true,
        "settings": {"mode": "only_ai", "tier": "auto", "models": {"blitz": model, "standard": model, "max": model}},
        "options": {"deny_data_collection": true},
    });
    serde_json::from_str(&core.agent_turn(request.to_string())).unwrap()
}

fn yes(core: &IrisCore) -> Value {
    serde_json::from_str(&core.agent_confirm(true)).unwrap()
}

#[test]
fn a_name_with_punctuation_is_asked_about_and_reaches_the_phone_word_for_word() {
    // one title is longer than the 80 characters of a plain phrase
    let long = format!("Beispielserie: {} (Staffel 2)", "Wie ich im Garten einen Drachen fand ".repeat(3).trim());
    for (tool, id, args) in [
        ("memory_forget", "memory.forget", json!({"fact": "Arzttermin: 3. Mai, 8:30 Uhr!"})),
        ("memory_forget", "memory.forget", json!({"fact": "name: Ada"})),
        ("call_start", "call.start", json!({"contact": "Dr. Beispiel (Arbeit, ...1234)"})),
        ("anime_progress", "anime.progress", json!({"title": "Beispiel:Null!!", "episode": 3})),
        ("anime_status", "anime.status", json!({"title": long, "status": "paused"})),
        ("favorite_run", "favorite.run", json!({"name": "Was gibt es heute?"})),
    ] {
        let (core, fake) = setup_with(vec![(200, calls(&[(tool, args.clone())])), (200, text("Erledigt."))], true);
        let r = turn(&core, "Mach das bitte");
        assert_eq!((&r["kind"], &r["id"], &r["args"]), (&json!("confirm"), &json!(id), &args), "{r}");
        assert!(fake.0.lock().unwrap().calls.is_empty(), "{id}: nothing before the yes");
        yes(&core);
        assert_eq!(fake.0.lock().unwrap().calls, [(id.to_string(), args)]);
    }
}

#[test]
fn a_similar_name_is_asked_about_again_with_the_real_one() {
    let answers = vec![
        (200, calls(&[("memory_forget", json!({"fact": "Türcode 4712"}))])),
        (200, calls(&[("memory_forget", json!({"fact": "Türcode 4711"}))])),
        (200, text("Vergessen.")),
    ];
    let (core, fake) = setup_with(answers, true);
    let similar = json!({"ok": false, "error": "ambiguous", "choices": ["Türcode 4711"]});
    let gone = json!({"ok": true, "fact": "Türcode 4711"});
    let phone = (similar.clone(), gone.clone());
    fake.on_call(move |_, args| if args["fact"] == "Türcode 4711" { phone.1.clone() } else { phone.0.clone() });
    assert_eq!(turn(&core, "Vergiss den Türcode 4712")["args"], json!({"fact": "Türcode 4712"}));
    // the yes was to another entry: the user is asked about this one
    let r = yes(&core);
    assert_eq!((&r["kind"], &r["args"]), (&json!("confirm"), &json!({"fact": "Türcode 4711"})), "{r}");
    let r = yes(&core);
    let results: Vec<&Value> = r["done"].as_array().unwrap().iter().map(|d| &d["result"]).collect();
    assert_eq!(results, [&similar, &gone], "{r}");
}
