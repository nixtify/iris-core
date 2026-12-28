//! Hidden names through the boundary (`privacy` of `agent_turn`): the real skills and store get clear text, the model's
//! provider gets placeholders. Invented names.

mod common;

use common::*;
use iris_ffi::{IrisCore, Workspace};
use serde_json::{json, Value};

fn say(core: &IrisCore, words: &str, privacy: Option<Value>) -> Value {
    let mut request = json!({
        "text": words,
        "lang": "de",
        "online": true,
        "settings": {"mode": "only_ai", "model": {"provider": {"kind": "open_router"}, "model": "m"}, "thinking": "off"},
    });
    if let Some(privacy) = privacy {
        request["privacy"] = privacy;
    }
    serde_json::from_str(&core.agent_turn(request.to_string())).unwrap()
}

fn sent(fake: &Fake) -> String {
    fake.0.lock().unwrap().requests.iter().map(|r| r["messages"].to_string()).collect()
}

#[test]
fn a_note_is_stored_with_the_name_and_the_stream_shows_it() {
    let (core, fake) = setup_with(vec![(200, calls(&[("note_create", json!({"title": "Geschenk für [Kontakt 1]"}))])), (200, text("Notiert: Geschenk für [Kontakt 1] , bald."))], true);
    let ws = Workspace::over(iris_store::Workspace::in_memory().unwrap());
    core.set_workspace(ws.clone());
    fake.0.lock().unwrap().sse = true;
    let r = say(&core, "Notiz: Geschenk für Anna", Some(json!({"contacts": ["Anna Müller"]})));
    assert_eq!(r["text"], "Notiert: Geschenk für Anna , bald.");
    assert!(!sent(&fake).contains("Anna"));
    assert_eq!(ws.store().try_read(iris_store::notes::all).unwrap()[0].0.title, "Geschenk für Anna");
    let shown = fake.said("open");
    assert_eq!(fake.said("answer"), ["Notiert: Geschenk für Anna , bald."]);
    assert_eq!(shown.last().unwrap(), "Notiert: Geschenk für Anna , bald.");
    assert!(shown.iter().all(|t| !t.contains('[')), "{shown:?}");
}

#[test]
fn without_the_field_names_go_out_and_a_misspelt_one_sends_nothing() {
    for privacy in [None, Some(Value::Null)] {
        let (core, fake) = setup(vec![(200, text("Hallo Anna."))]);
        assert_eq!(say(&core, "Grüß Anna", privacy)["text"], "Hallo Anna.");
        assert!(sent(&fake).contains("Grüß Anna") && !sent(&fake).contains("[Kontakt 1]"));
    }
    let (core, fake) = setup(vec![(200, text("Hallo Anna."))]);
    let r = say(&core, "Grüß Anna", Some(json!({"contact": ["Anna"]})));
    assert_eq!((&r["kind"], &r["error"]), (&json!("failed"), &json!("protocol")));
    assert!(sent(&fake).is_empty());
}
