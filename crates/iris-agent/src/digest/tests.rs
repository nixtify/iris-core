//! The request after a conversation against a scripted provider.

use super::*;
use crate::provider::Provider;
use iris_cloud::{HttpRequest, HttpResponse};
use std::sync::Mutex;

/// Answers with `reply` and keeps what was sent.
struct Script {
    reply: (u16, Value),
    sent: Mutex<Vec<Value>>,
}

impl Transport for Script {
    fn execute(&self, request: HttpRequest) -> iris_cloud::Result<HttpResponse> {
        self.sent.lock().unwrap().push(serde_json::from_slice(&request.body).unwrap());
        Ok(HttpResponse { status: self.reply.0, headers: Default::default(), body: self.reply.1.to_string().into_bytes() })
    }
}

fn filed(arguments: &Value) -> Value {
    let call = json!({"id": "c", "type": "function", "function": {"name": NAME, "arguments": arguments.to_string()}});
    json!({"choices": [{"finish_reason": "tool_calls", "message": {"content": null, "tool_calls": [call]}}]})
}

fn arguments(topic: usize) -> Value {
    json!({"summary": "Brüche erklärt.", "topic": topic, "title": "Matheklausur", "topic_summary": "Übt für Freitag."})
}

const SAID: [Said; 3] = [Said::Person("Erklär mir Brüche"), Said::Model { text: "Ein Teil vom Ganzen.", informed: Some(false) }, Said::Phone { action: Some("timer.set") }];
const TOPICS: [About; 2] = [About { title: Some("Garten"), summary: Some("Tomaten") }, About { title: None, summary: None }];

fn run(reply: (u16, Value), said: &[Said], belongs: &Belongs, privacy: Option<&Privacy>) -> (std::result::Result<Digest, Unmade>, Value) {
    let script = Script { reply, sent: Mutex::default() };
    let model = ModelRef { provider: Provider::Venice, model: "some-model".into(), thinks: true, levels: vec!["low".into()] };
    let made = digest(&script, &Ask { model: &model, lang: "de", deny_data_collection: false, privacy }, said, belongs);
    let sent = script.sent.into_inner().unwrap().remove(0);
    (made, sent)
}

/// What the model reads as data.
fn data(sent: &Value) -> Value {
    serde_json::from_str(sent["messages"][1]["content"].as_str().unwrap()).unwrap()
}

#[test]
fn the_model_reads_the_conversation_and_the_topics_and_gets_one_tool() {
    let (made, sent) = run((200, filed(&arguments(1))), &SAID, &Belongs::Choose(&TOPICS), None);
    let topic = Topic { index: Some(0), title: "Matheklausur".into(), summary: "Übt für Freitag.".into() };
    assert_eq!(made.unwrap(), Digest { summary: "Brüche erklärt.".into(), topic: Some(topic) });
    assert_eq!(data(&sent), json!({
        "conversation": [{"user": "Erklär mir Brüche"}, {"assistant": "Ein Teil vom Ganzen."}, {"answered_by_the_phone": "timer.set"}],
        "topics": [{"topic": 1, "title": "Garten", "summary": "Tomaten"}, {"topic": 2, "title": null, "summary": null}],
    }));
    assert_eq!(sent["tools"].as_array().unwrap().len(), 1);
    let schema = &sent["tools"][0]["function"]["parameters"];
    assert_eq!((&schema["properties"]["topic"]["maximum"], schema["required"].as_array().unwrap().len()), (&json!(2), 4));
    // no thinking, and not the persona
    assert_eq!(sent["reasoning"]["enabled"], false);
    assert!(sent["messages"][0]["content"].as_str().unwrap().starts_with(&words("de").task));
    let new = run((200, filed(&arguments(0))), &SAID, &Belongs::Choose(&[]), None).0.unwrap();
    assert_eq!(new.topic.unwrap().index, None);
}

#[test]
fn a_settled_topic_is_not_up_for_choice() {
    let topic = About { title: Some("Garten"), summary: None };
    let (made, sent) = run((200, filed(&arguments(7))), &SAID, &Belongs::To { topic, others: &["Tomaten gesät."] }, None);
    assert_eq!(made.unwrap().topic.unwrap().index, None);
    assert_eq!(data(&sent)["topic"], json!({"title": "Garten", "summary": null, "conversations": ["Tomaten gesät."]}));
    assert!(sent["tools"][0]["function"]["parameters"]["properties"].get("topic").is_none());
    let (made, sent) = run((200, filed(&json!({"summary": "Kurz."}))), &SAID, &Belongs::Untold, None);
    assert_eq!(made.unwrap(), Digest { summary: "Kurz.".into(), topic: None });
    assert_eq!(data(&sent).as_object().unwrap().len(), 1, "it is not told that there is a topic");
    assert_eq!(sent["tools"][0]["function"]["parameters"]["required"], json!(["summary"]));
}

#[test]
fn an_answer_that_says_too_little_cannot_be_used() {
    let without = |field: &str| {
        let mut arguments = arguments(1);
        arguments.as_object_mut().unwrap().remove(field);
        filed(&arguments)
    };
    let with = |field: &str, value: Value| {
        let mut arguments = arguments(1);
        arguments[field] = value;
        filed(&arguments)
    };
    let text = json!({"choices": [{"message": {"content": "Thema: Mathe"}}]});
    let other = json!({"choices": [{"message": {"tool_calls": [{"id": "c", "function": {"name": "memory_add", "arguments": arguments(1).to_string()}}]}}]});
    let bad = [without("summary"), without("topic"), without("title"), without("topic_summary"), with("summary", json!(" ")), with("title", json!("")), with("topic", json!(3)), with("topic", json!("eins")), with("topic", json!(-1)), text, other];
    for reply in bad {
        let made = run((200, reply.clone()), &SAID, &Belongs::Choose(&TOPICS), None).0;
        assert!(made.is_err_and(is_unusable), "{reply}");
    }
    // only an answer of the model counts against a conversation; a server that fails says nothing about it
    for status in [401, 402, 404, 408, 429, 500, 503, 520] {
        let made = run((status, json!({})), &SAID, &Belongs::Untold, None).0;
        assert!(matches!(made, Err(Unmade::Unanswered(_))), "{status}: {made:?}");
    }
    for status in [400, 413, 422] {
        assert_eq!(run((status, json!({})), &SAID, &Belongs::Untold, None).0, Err(Unmade::Refused), "{status}");
    }
}

fn is_unusable(unmade: Unmade) -> bool {
    unmade == Unmade::Unusable
}

#[test]
fn a_summary_that_is_too_long_is_cut() {
    let long = json!({"summary": "Wort ".repeat(2_000), "topic": 0, "title": "T", "topic_summary": "Wort ".repeat(2_000)});
    let made = run((200, filed(&long)), &SAID, &Belongs::Choose(&[]), None).0.unwrap();
    for summary in [made.summary, made.topic.unwrap().summary] {
        assert!(estimate(&summary) <= SUMMARY && summary.ends_with("Wort…"));
    }
}

#[test]
fn of_a_long_conversation_the_beginning_and_the_end_are_read() {
    let texts: Vec<String> = (0..300).map(|n| format!("{n} {}", "ä".repeat(100))).chain(["Wort ".repeat(9_000)]).collect();
    let said: Vec<Said> = texts.iter().map(|t| Said::Person(t)).collect();
    let (_, sent) = run((200, filed(&arguments(0))), &said, &Belongs::Untold, None);
    let data = data(&sent);
    let read = data["conversation"].as_array().unwrap();
    assert!(estimate(&data.to_string()) <= CONVERSATION + 50, "{}", estimate(&data.to_string()));
    assert_eq!(read[1]["user"].as_str().unwrap(), texts[1]);
    assert_eq!(read[2]["left_out"].as_u64().unwrap() as usize + read.len() - 1, texts.len());
    assert!(read.len() > 50 && read.last().unwrap()["user"].as_str().unwrap().ends_with("Wort…"));
}

#[test]
fn names_are_hidden_from_the_model_and_put_back() {
    let privacy = Privacy { contacts: vec!["Alex Beispiel".into()], places: vec!["Musterstadt".into()] };
    let said = [Said::Person("Alex Beispiel kommt nach Musterstadt")];
    let topics = [About { title: Some("Besuch von Alex Beispiel"), summary: None }];
    let answer = json!({"summary": "[Kontakt 1] kommt.", "topic": 1, "title": "Besuch von [Kontakt 1]", "topic_summary": "In [Ort 1]."});
    let (made, sent) = run((200, filed(&answer)), &said, &Belongs::Choose(&topics), Some(&privacy));
    assert!(!sent.to_string().contains("Alex") && !sent.to_string().contains("Musterstadt"), "{sent}");
    let made = made.unwrap();
    assert_eq!((made.summary.as_str(), made.topic.unwrap().summary.as_str()), ("Alex Beispiel kommt.", "In Musterstadt."));
    let made_up = json!({"summary": "[Kontakt 7] kommt.", "topic": 1, "title": "Besuch", "topic_summary": "Bald."});
    assert!(run((200, filed(&made_up)), &said, &Belongs::Choose(&topics), Some(&privacy)).0.is_err_and(is_unusable));
}

/// Written as text, a line break is `\n`, and its `n` would stand against the name after it.
#[test]
fn a_name_at_the_start_of_a_line_is_hidden_too() {
    let privacy = Privacy { contacts: vec!["Alex Beispiel".into()], places: vec!["Musterdorf".into()] };
    let said = [Said::Person("Wer kommt?\nAlex Beispiel\nMusterdorf"), Said::Model { text: "Liste:\n- ok\nAlex", informed: Some(false) }];
    let topics = [About { title: Some("Gäste"), summary: Some("Kommt:\nMusterdorf") }];
    let answer = json!({"summary": "ok", "topic": 1, "title": "Gäste", "topic_summary": "ok"});
    let (made, sent) = run((200, filed(&answer)), &said, &Belongs::Choose(&topics), Some(&privacy));
    made.unwrap();
    let sent = sent.to_string();
    assert!(!sent.contains("Alex") && !sent.contains("Musterdorf"), "{sent}");
}

/// What the request costs beyond the conversation. Raise the numbers only on purpose, and say so in the PR.
#[test]
fn the_task_is_short() {
    for lang in ["de", "en"] {
        let w = words(lang);
        let tool = tool(w, &Belongs::Choose(&TOPICS)).function().to_string();
        let size = estimate(&w.task) + estimate(&w.choose).max(estimate(&w.fixed)) + estimate(&tool);
        assert!(size <= 750, "{size} in {lang}");
    }
}
