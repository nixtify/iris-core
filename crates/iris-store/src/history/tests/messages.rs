//! Conversations and messages: what is written and what is not kept.

use super::*;
use serde_json::Value;

#[test]
fn a_message_comes_back_as_it_was() {
    let f = fixture();
    let id = f.begin();
    let calls = json!([{"id": "c1", "type": "function", "function": {"name": "weather_show", "arguments": "{\"day\":\"morgen\"}"}}]);
    let contents = [
        Content::person("Wie wird's morgen? 🌧\nUnd \"übermorgen\"?"),
        Content { tool_calls: Some(calls.clone()), shown: false, ..Content::model("", true) },
        Content { tool_calls: Some(calls), shown: true, ..Content::tool("weather.show", json!({"ok": true, "max": 7.3, "rain": 0.1})) },
        Content { state: Completion::Aborted, ..Content::model("Morgen regn", true) },
        Content { state: Completion::Failed, informed: None, ..Content::model("", false) },
        Content::phone("Es ist 12 Uhr.", "clock.time"),
    ];
    for content in &contents {
        f.pass(5);
        f.write(|w| w.add(&id, content)).unwrap();
    }
    let page = f.read(|r| r.page(Scope::Conversation(&id), true, None, 9)).unwrap();
    assert_eq!(page.messages.iter().map(|m| m.content.clone()).collect::<Vec<_>>(), contents);
    assert_eq!(page.messages.iter().map(|m| (m.seq, m.at - START)).collect::<Vec<_>>(), [(1, 5), (2, 10), (3, 15), (4, 20), (5, 25), (6, 30)]);
    assert!(page.messages.iter().all(|m| m.omitted.is_none() && m.conversation == id));
    // without `hidden` the call is missing
    assert_eq!(f.read(|r| r.page(Scope::Conversation(&id), false, None, 9)).unwrap().messages.len(), 5);
}

/// A question before an action keeps its own value, whatever the answer after it says (package 1.18a2).
#[test]
fn a_question_and_the_answer_after_it_are_informed_on_their_own() {
    let f = fixture();
    let id = f.begin();
    f.write(|w| {
        w.add(&id, &Content::model("An Alex Beispiel senden?", true))?;
        w.add(&id, &Content::person("Nein"))?;
        w.add(&id, &Content::model("Gut, dann nicht.", false))
    })
    .unwrap();
    let informed: Vec<_> = f.read(|r| r.page(Scope::Everything, false, None, 9)).unwrap().messages.iter().map(|m| m.content.informed).collect();
    assert_eq!(informed, [Some(true), None, Some(false)]);
}

#[test]
fn results_with_messages_of_others_are_not_kept() {
    let f = fixture();
    let id = f.begin();
    let secret = "Treffen um acht am Hafen";
    let result = json!({"ok": true, "notifications": [{"from": "Alex", "text": secret}]});
    for action in ["notification.read", "notification.reply"] {
        for content in [Content::tool(action, result.clone()), Content { result: Some(result.clone()), ..Content::phone("Eine Nachricht.", action) }] {
            let kept = f.write(|w| w.add(&id, &content)).unwrap();
            assert_eq!((kept.content.result, kept.omitted), (None, Some(Omitted::Private)));
            assert_eq!(kept.content.action.as_deref(), Some(action), "the card can still say what is missing");
        }
    }
    assert!(!f.on_disk(secret));
    assert!(f.found("Hafen").is_empty());
    // what Iris said about it stays
    let answer = f.write(|w| w.add(&id, &Content::model("Alex will dich um acht treffen.", true))).unwrap();
    assert_eq!((answer.content.text.as_str(), answer.omitted), ("Alex will dich um acht treffen.", None));
}

/// Without a model the answer is the wording of the messages itself.
#[test]
fn what_the_phone_read_out_is_not_kept() {
    let f = fixture();
    let id = f.begin();
    let read_out = "Alex schreibt: Treffen um acht am Hafen";
    let answers = [
        Content::phone(read_out, "notification.read"),
        Content { state: Completion::Aborted, ..Content::phone(read_out, "notification.read") },
        Content { result: Some(json!({"text": read_out})), ..Content::phone(read_out, "notification.read") },
    ];
    for content in &answers {
        let kept = f.write(|w| w.add(&id, content)).unwrap();
        assert_eq!((kept.content.text.as_str(), kept.content.result.as_ref(), kept.omitted), ("", None, Some(Omitted::Private)));
        assert_eq!((kept.content.action.as_deref(), kept.content.shown, kept.content.state), (Some("notification.read"), true, content.state));
        assert_eq!(f.read(|r| r.message(&kept.id)).unwrap(), kept);
    }
    // neither in the table nor in the search, and not in the bytes of the file or its log
    assert_eq!(f.texts(Scope::Everything), ["", "", ""]);
    assert!(f.found("Hafen").is_empty() && f.found("schreibt").is_empty());
    assert!(!f.on_disk("Treffen") && !f.on_disk("Hafen"));

    // what the person wrote, and other answers of the phone, stay
    for (text, action) in [("Gesendet an Alex: Bin um acht da", "notification.reply"), ("Es ist 12 Uhr.", "clock.time")] {
        let kept = f.write(|w| w.add(&id, &Content::phone(text, action))).unwrap();
        assert_eq!((kept.content.text.as_str(), kept.omitted), (text, None));
    }
    assert_eq!(f.found("Bin um acht").len(), 1);
    // so does what the model says, even when somebody notes the action with it
    let model = Content { action: Some("notification.read".into()), ..Content::model("Alex will sich treffen.", true) };
    assert_eq!(f.write(|w| w.add(&id, &model)).unwrap().content, model);
}

/// Whether something may be kept goes by its action, so a missing or wrong one must not pass as harmless.
#[test]
fn answers_of_the_phone_and_results_say_where_they_come_from() {
    let f = fixture();
    let id = f.begin();
    let read_out = "Alex schreibt: Treffen um acht am Hafen";
    let add = |content: Content| f.write(|w| w.add(&id, &content));
    invalid(add(Content { action: None, ..Content::phone(read_out, "") }), "message_action");
    // the second is what the core's own answer calls it, the last a slip of the pen
    for wrong in ["", "notifications", "notification", "Notification.read", "notification.read "] {
        invalid(add(Content::phone(read_out, wrong)), "message_action");
    }
    invalid(add(Content::tool("", json!({"text": read_out}))), "message_action");
    assert!(f.read(|r| r.page(Scope::Everything, true, None, 9)).unwrap().messages.is_empty() && !f.on_disk("Hafen"));

    let kept = add(Content::phone("Das habe ich nicht verstanden.", NO_ACTION)).unwrap();
    assert_eq!((kept.content.text.as_str(), kept.content.action.as_deref(), kept.omitted), ("Das habe ich nicht verstanden.", Some(NO_ACTION), None));
    // `none` is for such an answer only: data always comes from an action, and only that says whether it may be kept
    invalid(add(Content { result: Some(json!({})), ..Content::phone("Hier.", NO_ACTION) }), "message_action");
    invalid(add(Content::tool(NO_ACTION, json!({}))), "message_action");
    invalid(add(Content { action: Some(NO_ACTION.into()), ..Content::model("Ja", false) }), "message_action");
    invalid(add(Content { action: Some(NO_ACTION.into()), ..Content::person("Ja") }), "message_action");
    assert_eq!(f.texts(Scope::Everything).len(), 1);
}

#[test]
fn no_action_is_called_none() {
    assert!(iris_core::actions::registry().get(NO_ACTION).is_none());
}

/// Text from a web page has them within words, and an emoji of a family is held together by one.
#[test]
fn characters_nobody_sees_hide_no_word() {
    let f = fixture();
    let id = f.begin();
    for c in ['\u{ad}', '\u{200b}', '\u{200c}', '\u{200d}', '\u{200e}', '\u{200f}', '\u{2060}', '\u{feff}'] {
        let text = "Hafermilch 👨👩👧".chars().flat_map(|letter| [letter, c]).collect::<String>();
        let said = f.say(&id, &text);
        assert_eq!(said.content.text, text, "the message itself keeps them");
        for word in ["Hafermilch", "👨👩👧"] {
            assert_eq!(f.found(word), [said.place], "{word} {c:?}");
        }
        assert_sound(&f.raw());
        f.write(|w| w.forget_message(&said.id)).unwrap();
        assert!(f.found("Hafermilch").is_empty());
        assert_sound(&f.raw());
    }
}

/// A provider may refuse a conversation in which a call has no answer, so what cannot be kept is kept without its content.
#[test]
fn every_call_keeps_an_answer() {
    let f = fixture();
    let id = f.begin();
    let secret = "Treffen um acht am Hafen";
    // the third is a tool of an MCP server, the last is what the model calls the second one
    let results = [
        ("clock.time", None),
        ("notification.read", Some(Omitted::Private)),
        ("metrolist.search", Some(Omitted::Foreign)),
        ("notification_read", Some(Omitted::Foreign)),
    ];
    let call = |n: usize| json!({"id": format!("c{n}"), "type": "function", "function": {"name": results[n].0, "arguments": "{}"}});
    let calls: Vec<Value> = (0..results.len()).map(call).collect();
    f.write(|w| w.add(&id, &Content { tool_calls: Some(json!(calls)), shown: false, ..Content::model("", false) })).unwrap();
    for (n, (action, omitted)) in results.into_iter().enumerate() {
        let result = json!({"ok": true, "text": if omitted.is_some() { secret } else { "12:00" }});
        let kept = f.write(|w| w.add(&id, &Content { tool_calls: Some(json!([call(n)])), ..Content::tool(action, result.clone()) })).unwrap();
        assert_eq!((kept.omitted, kept.content.result), (omitted, omitted.is_none().then_some(result)), "{action}");
        assert_eq!(kept.content.action.as_deref(), Some(action));
    }
    let page = f.read(|r| r.page(Scope::Conversation(&id), true, None, 9)).unwrap();
    let ids = |m: &Message| m.content.tool_calls.as_ref().unwrap().as_array().unwrap().iter().map(|c| c["id"].clone()).collect::<Vec<_>>();
    assert_eq!(ids(&page.messages[0]), page.messages[1..].iter().flat_map(ids).collect::<Vec<_>>());
    assert!(!f.on_disk(secret));
}

/// The rule goes by the name of the module; this notices when it is called something else.
#[test]
fn the_module_with_messages_of_others_exists() {
    let ids: Vec<&str> = iris_core::actions::registry().all().iter().map(|a| a.id.as_str()).filter(|id| id.starts_with("notification")).collect();
    assert_eq!(ids, ["notification.read", "notification.reply"]);
}

#[test]
fn a_large_result_is_not_kept() {
    let f = fixture();
    let id = f.begin();
    let kept = |result: Value| f.write(|w| w.add(&id, &Content::tool("weather.show", result))).unwrap();
    // two quotes around it
    let fits = kept(json!("x".repeat(MAX_RESULT - 2)));
    assert!(fits.content.result.is_some() && fits.omitted.is_none());
    let large = kept(json!("x".repeat(MAX_RESULT - 1)));
    assert_eq!((large.content.result, large.omitted), (None, Some(Omitted::TooLarge)));
    // counted in bytes
    assert_eq!(kept(json!("ü".repeat(MAX_RESULT / 2))).omitted, Some(Omitted::TooLarge));
}

/// It could be written, but not read again, and would block every page it is on.
#[test]
fn json_that_cannot_be_read_back_is_not_kept() {
    let f = fixture();
    let id = f.begin();
    let deep = (0..200).fold(json!(1), |inner, _| json!([inner]));
    let kept = f.write(|w| w.add(&id, &Content::tool("weather.show", deep.clone()))).unwrap();
    assert_eq!((kept.content.result, kept.omitted), (None, Some(Omitted::TooLarge)));
    invalid(f.write(|w| w.add(&id, &Content { tool_calls: Some(deep), ..Content::model("", false) })), "message_tool_calls");
    assert_eq!(f.read(|r| r.page(Scope::Everything, true, None, 9)).unwrap().messages.len(), 1);
}

#[test]
fn a_message_that_makes_no_sense_is_refused() {
    let f = fixture();
    let id = f.begin();
    let add = |content: Content| f.write(|w| w.add(&id, &content));
    let model = || Content::model("Ja", false);
    invalid(add(Content { source: Source::Person, ..model() }), "message_source");
    invalid(add(Content { source: Source::Model, ..Content::person("Ja") }), "message_source");
    invalid(add(Content { text: "{}".into(), ..Content::tool("weather.show", json!({})) }), "message_text");
    invalid(add(Content { action: None, ..Content::tool("notification.read", json!({})) }), "message_action");
    invalid(add(Content { result: Some(json!({})), ..model() }), "message_action");
    missing(f.write(|w| w.add("weg", &model())), Table::Conversation);
    assert_eq!(f.read(|r| r.conversation(&id)).unwrap().last_at, None);
}

#[test]
fn one_conversation_goes_on_at_a_time() {
    let f = fixture();
    assert_eq!(f.read(|r| r.running()).unwrap(), None);
    let first = f.begin();
    f.pass(10);
    f.say(&first, "Hallo");
    f.pass(40 * 60_000);
    let second = f.begin();
    // it ended with its last message, not when the next one began
    assert_eq!(f.conversation(&first).ended_at, Some(START + 10));
    assert_eq!(f.read(|r| r.running()).unwrap().unwrap().id, second);
    assert_eq!(f.conversation(&second).started_at, START + 10 + 40 * 60_000);
    assert!(f.raw().execute("INSERT INTO conversation(id, started_at) VALUES ('x', 0)", []).is_err(), "the file knows it too");
    f.write(|w| w.end()).unwrap();
    f.write(|w| w.end()).unwrap();
    assert_eq!(f.read(|r| r.running()).unwrap(), None);
    missing(f.read(|r| r.conversation(&second)), Table::Conversation);
    // no text went with it, so the file is not written anew
    let deletions: i64 = f.raw().query_row("SELECT count(*) FROM sqlite_sequence WHERE name = 'traces'", [], |r| r.get(0)).unwrap();
    assert_eq!(deletions, 0);
}

#[test]
fn an_answer_may_come_after_its_conversation_has_ended() {
    let f = fixture();
    let topic = f.new_topic();
    let old = f.concluded("Frage", &topic);
    let new = f.begin();
    f.pass(100);
    f.write(|w| w.add(&old, &Content::model("Späte Antwort", false))).unwrap();
    let late = f.conversation(&old);
    assert_eq!((late.ended_at, late.last_at, late.processed), (Some(START + 101), Some(START + 101), Processed::Open));
    assert_eq!(f.topic(&topic).last_active_at, START + 101);
    assert_eq!(f.read(|r| r.running()).unwrap().unwrap().id, new);
}

#[test]
fn a_conversation_has_one_receiver() {
    let f = fixture();
    let id = f.begin();
    f.say(&id, "Hallo");
    assert_eq!(f.conversation(&id).receiver, None);
    f.write(|w| w.send_to(&id, "venice")).unwrap();
    f.write(|w| w.send_to(&id, "venice")).unwrap();
    let other = f.write(|w| w.send_to(&id, "openrouter"));
    assert!(matches!(other, Err(Error::OtherReceiver(ref c)) if *c == id), "{other:?}");
    assert_eq!(f.conversation(&id).receiver.as_deref(), Some("venice"));
    missing(f.write(|w| w.send_to("weg", "venice")), Table::Conversation);
    let next = f.begin();
    invalid(f.write(|w| w.send_to(&next, "")), "conversation_receiver");
}

#[test]
fn a_failed_or_panicking_change_leaves_nothing() {
    let f = fixture();
    let id = f.begin();
    f.say(&id, "Hallo");
    missing(
        f.write(|w| {
            w.add(&id, &Content::person("halb"))?;
            w.forget_message("weg")
        }),
        Table::Message,
    );
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        f.write(|w| -> Result<()> {
            w.forget_conversation(&id)?;
            panic!("on purpose");
        })
    }));
    assert!(panicked.is_err());
    assert_eq!(f.texts(Scope::Everything), ["Hallo"]);
    f.say(&id, "Weiter");
    assert_eq!(f.texts(Scope::Everything), ["Hallo", "Weiter"]);
}
