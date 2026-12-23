//! Hidden names in the whole loop, checked on the bodies that are sent. Invented names.

use super::*;
use crate::Privacy;

/// Answers lookups with a text that names people, and keeps what it was asked to do.
#[derive(Default)]
struct Named(Mutex<Vec<Checked>>);

const RESULT: &str = "Anna, 0176 1234567, 2026-11-20";

impl Executor for Named {
    fn execute(&self, action: &Checked) -> Value {
        self.0.lock().unwrap().push(action.clone());
        json!({"ok": true, "text": RESULT})
    }
}

fn privacy() -> Privacy {
    Privacy { contacts: vec!["Anna Müller".into()], places: vec!["Musterstadt".into()] }
}

fn history() -> Vec<Earlier> {
    serde_json::from_value(json!([{"role": "user", "content": "Kennst du Anna?"}, {"role": "assistant", "content": "Anna wohnt in Musterstadt."}])).unwrap()
}

fn contents(body: &Value) -> Vec<&str> {
    body["messages"].as_array().unwrap().iter().filter_map(|m| m["content"].as_str()).collect()
}

#[test]
fn no_name_is_in_the_body_except_in_results_of_plain_modules() {
    let replies = vec![calls(&[("note_show", json!({})), ("calendar_show", json!({}))]), text("[Kontakt 1] kommt am Freitag.")];
    let script = Script::new(replies);
    let (m, actions, privacy, history) = (model(), every(), privacy(), history());
    let request = Request { privacy: Some(&privacy), memory: "Anna ist die Schwester.", history: &history, ..request("Wann kommt Anna Müller nach Musterstadt?", &m, &actions) };
    let outcome = Agent::new(script.clone()).start(request, &Named::default());
    let Outcome::Answer { text, done, .. } = outcome else { panic!("{outcome:?}") };
    assert_eq!(text, "Anna kommt am Freitag.");
    assert_eq!(done[0].result["text"], RESULT, "the app gets clear text");
    let sent = script.sent();
    let [system, user, assistant, sentence, note, calendar] = contents(&sent[1])[..] else { panic!("{}", sent[1]) };
    assert!(system.contains("[Kontakt 1] ist die Schwester.") && system.contains("[Nummer 1]"));
    assert_eq!([user, assistant, sentence], ["Kennst du [Kontakt 1]?", "[Kontakt 1] wohnt in [Ort 1].", "Wann kommt [Kontakt 2] nach [Ort 1]?"]);
    let note: Value = serde_json::from_str(note).unwrap();
    assert_eq!(note["text"], "[Kontakt 1], [Nummer 1], 2026-11-20");
    assert!(calendar.contains(RESULT));
    for (body, plain) in [(&sent[0], 0), (&sent[1], 1)] {
        let body = body["messages"].to_string();
        for hidden in ["Anna", "Müller", "Musterstadt", "1234567"] {
            let allowed = if RESULT.contains(hidden) { plain } else { 0 };
            assert_eq!(body.matches(hidden).count(), allowed, "{hidden} in {body}");
        }
    }
}

#[test]
fn without_privacy_the_body_is_as_before() {
    let body = |privacy: Option<&Privacy>| {
        let script = Script::new(vec![calls(&[("note_show", json!({}))]), text("Ja.")]);
        let (m, actions, history) = (model(), every(), history());
        let _ = Agent::new(script.clone()).start(Request { privacy, memory: "Anna", history: &history, ..request("Anna?", &m, &actions) }, &Named::default());
        script.sent()
    };
    let plain = body(None);
    let (m, actions, now) = (model(), every(), prompt::clock(NOW, "Europe/Berlin").unwrap());
    let guidance = crate::guidance::offered_from(crate::guidance::of, &select::offered(&actions, &[]), &[]);
    assert_eq!(plain[0]["messages"][0]["content"], prompt::system("de", &now, &guidance.text, "Anna"));
    assert_eq!(plain[0]["messages"][3]["content"], request("Anna?", &m, &actions).text);
    assert!(contents(&plain[1]).last().unwrap().contains(RESULT));
    // with nothing to hide only the rule is added
    let nobody = body(Some(&Privacy::default()));
    let (with, without) = (contents(&nobody[0]), contents(&plain[0]));
    assert_eq!(with[1..], without[1..]);
    assert!(with[0].starts_with(without[0]) && with[0].len() > without[0].len());
}

#[test]
fn an_action_gets_the_name_and_a_made_up_placeholder_is_refused() {
    let replies = vec![
        calls(&[("note_add", json!({"text": "Geschenk für [Kontakt 1]"})), ("note_add", json!({"text": "Geschenk für [Kontakt 2]"}))]),
        text("Notiert für [Kontakt 1]."),
    ];
    let script = Script::new(replies);
    let phone = Phone::default();
    let (m, actions, privacy) = (model(), every(), privacy());
    let outcome = Agent::new(script.clone()).start(Request { privacy: Some(&privacy), ..request("Notiz: Geschenk für Anna", &m, &actions) }, &phone);
    assert!(matches!(outcome, Outcome::Answer { ref text, .. } if text == "Notiert für Anna."), "{outcome:?}");
    let notes: Vec<Value> = phone.0.lock().unwrap().iter().map(|c| c.args["text"].clone()).collect();
    assert_eq!(notes, ["Geschenk für Anna"]);
    let second = &script.sent()[1];
    assert_eq!(*contents(second).last().unwrap(), json!({"ok": false, "error": "unknown_placeholder"}).to_string());
    assert!(!second["messages"].to_string().contains("Anna"), "nor in the calls that go back");
}

#[test]
fn without_privacy_a_text_that_looks_like_a_placeholder_is_a_text() {
    let script = Script::new(vec![calls(&[("notification_reply", json!({"message": "[Kontakt 1]"}))]), text("Ja.")]);
    let (m, actions) = (model(), every());
    let outcome = Agent::new(script).start(request("Antworte", &m, &actions), &Phone::default());
    assert!(matches!(outcome, Outcome::Confirm { .. }), "{outcome:?}");
}

#[test]
fn the_user_is_asked_with_the_name_and_the_turn_stays_hidden_after_the_yes() {
    let script = Script::new(vec![calls(&[("call_start", json!({"contact": "[Kontakt 1]"}))]), text("Ich rufe [Kontakt 1] an.")]);
    let (m, actions, privacy, phone) = (model(), every(), privacy(), Named::default());
    let mut agent = Agent::new(script.clone());
    let asked = agent.start(Request { privacy: Some(&privacy), ..request("Ruf Anna an", &m, &actions) }, &phone);
    assert!(matches!(asked, Outcome::Confirm { ref args, .. } if args["contact"] == "Anna"), "{asked:?}");
    let outcome = agent.confirm(true, &phone);
    assert!(matches!(outcome, Outcome::Answer { ref text, .. } if text == "Ich rufe Anna an."), "{outcome:?}");
    assert!(!script.sent()[1]["messages"].to_string().contains("Anna"));
}
