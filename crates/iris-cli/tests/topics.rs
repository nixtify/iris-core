//! From a conversation to its topic and back into the next one: the history (`iris-store`) and the requests to the model
//! (`iris-agent`) together, against a scripted provider. The app does the same behind `iris-ffi`.

use iris_agent::digest::{self, About, Ask, Belongs, Unmade};
use iris_agent::recall::{recalled, Recalled};
use iris_agent::stored::Said;
use iris_agent::{HttpRequest, HttpResponse, Message, ModelRef, Provider, Transport};
use iris_store::history::{Case, Content, Fault, Made, MadeTopic, Message as Kept, Place, Processed, Reader, Role, Source, NO_ACTION};
use iris_store::History;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Mutex;

/// Answers each request with the next of `replies` and keeps the bodies.
#[derive(Default)]
struct Script {
    replies: Mutex<VecDeque<(u16, Value)>>,
    sent: Mutex<Vec<String>>,
}

impl Transport for Script {
    fn execute(&self, request: HttpRequest) -> iris_cloud::Result<HttpResponse> {
        self.sent.lock().unwrap().push(String::from_utf8(request.body).unwrap());
        let (status, body) = self.replies.lock().unwrap().pop_front().expect("a reply for every request");
        Ok(HttpResponse { status, headers: Default::default(), body: body.to_string().into_bytes() })
    }
}

impl Script {
    fn files(&self, topic: usize, title: &str, summary: &str) {
        let arguments = json!({"summary": format!("Kurz: {summary}"), "topic": topic, "title": title, "topic_summary": summary});
        let call = json!({"id": "c", "type": "function", "function": {"name": "file_conversation", "arguments": arguments.to_string()}});
        self.replies.lock().unwrap().push_back((200, json!({"choices": [{"message": {"content": null, "tool_calls": [call]}}]})));
    }
}

fn said(message: &Kept) -> Option<Said<'_>> {
    let Content { role, source, text, action, informed, .. } = &message.content;
    match (role, source) {
        (Role::User, _) => Some(Said::Person(text)),
        (Role::Assistant, Source::Model) => Some(Said::Model { text, informed: *informed }),
        (Role::Assistant, _) => Some(Said::Phone { action: action.as_deref().filter(|a| *a != NO_ACTION) }),
        (Role::Tool, _) => None,
    }
}

fn ask(script: &Script, case: &Case) -> Result<Made, Fault> {
    let model = ModelRef { provider: Provider::Venice, model: "some-model".into(), thinks: false, levels: Vec::new() };
    let ask = Ask { model: &model, lang: "de", deny_data_collection: false, privacy: None };
    let said: Vec<Said> = case.messages.iter().filter_map(said).collect();
    let about = |t: &'_ iris_store::history::Topic| (t.title.clone(), t.summary.clone());
    let known: Vec<_> = match &case.place {
        Place::Open(topics) => topics.iter().map(about).collect(),
        Place::Fixed { topic, .. } => vec![about(topic)],
        Place::Untold => Vec::new(),
    };
    let known: Vec<About> = known.iter().map(|(title, summary)| About { title: title.as_deref(), summary: summary.as_deref() }).collect();
    let others: Vec<&str> = if let Place::Fixed { others, .. } = &case.place { others.iter().map(String::as_str).collect() } else { Vec::new() };
    let belongs = match &case.place {
        Place::Open(_) => Belongs::Choose(&known),
        Place::Fixed { .. } => Belongs::To { topic: known[0], others: &others },
        Place::Untold => Belongs::Untold,
    };
    let made = digest::digest(script, &ask, &said, &belongs).map_err(|unmade| match unmade {
        Unmade::Unusable => Fault::Unusable,
        Unmade::Refused => Fault::Refused,
        Unmade::Unanswered(_) => Fault::Unanswered,
    })?;
    let id = |index: usize| match &case.place {
        Place::Open(topics) => topics[index].id.clone(),
        _ => unreachable!("only a choice has an index"),
    };
    Ok(Made { summary: made.summary, topic: made.topic.map(|t| MadeTopic { id: t.index.map(id), title: t.title, summary: t.summary }) })
}

/// A finished conversation: the person asks, then these answers.
fn talk(history: &History, question: &str, answers: &[Content]) -> String {
    let talked = history.write(|w| {
        let id = w.go_on(Some("venice"))?.id;
        let asked = w.add(&id, &Content::person(question))?.place;
        w.send_to(&id, "venice")?;
        for answer in answers {
            w.add(&id, &Content { answers: Some(asked), ..answer.clone() })?;
        }
        w.end()?;
        Ok(id)
    });
    talked.unwrap()
}

/// What the model gets to know of the topic that was taken up.
fn context(r: &Reader) -> iris_store::history::Result<Vec<(String, Option<bool>)>> {
    let Some(known) = r.recall("venice")? else { return Ok(Vec::new()) };
    let said: Vec<Said> = known.messages.iter().filter_map(said).collect();
    let last = known.last.as_ref().and_then(|c| c.summary.as_deref());
    let topic = Recalled { title: known.topic.title.as_deref(), summary: known.topic.summary.as_deref(), last, said: &said, informed: known.informed };
    let text = |message: Message| match message {
        Message::User { content } | Message::Assistant { content: Some(content), .. } => content,
        other => panic!("{other:?}"),
    };
    Ok(recalled(&topic, "de").into_iter().map(|e| (text(e.message), e.informed)).collect())
}

#[test]
fn a_conversation_is_filed_and_taken_up_again() {
    let (history, script) = (History::in_memory().unwrap(), Script::default());
    let first = talk(&history, "Erklär mir Brüche", &[Content::model("Ein Teil vom Ganzen.", false), Content::phone("Zahnarzt um neun", "calendar.show")]);
    script.files(0, "Matheklausur", "Übt Brüche.");
    assert_eq!(history.conclude_due("venice", 3, |case| ask(&script, case)).unwrap(), 1);
    // the second one is about the same, and somebody else's words are in it
    let second = talk(&history, "Was schreibt Alex zur Klausur?", &[Content::model("Alex schreibt: Raum 12", true)]);
    script.files(1, "Matheklausur", "Übt Brüche. Laut Alex in Raum 12.");
    assert_eq!(history.conclude_due("venice", 3, |case| ask(&script, case)).unwrap(), 1);
    let topics = history.read(|r| r.topics()).unwrap();
    assert_eq!((topics.len(), topics[0].title.as_deref()), (1, Some("Matheklausur")));
    assert_eq!(history.read(|r| r.conversations(Some(&topics[0].id))).unwrap().iter().map(|c| &c.id).collect::<Vec<_>>(), [&first, &second]);
    // what the phone answered never left it
    let sent = script.sent.lock().unwrap().join("\n");
    assert!(sent.contains("calendar.show") && sent.contains("Raum 12") && !sent.contains("Zahnarzt"));

    // the model takes it up by its title
    let id = history.write(|w| Ok(w.go_on(Some("venice"))?.id)).unwrap();
    assert_eq!(history.read(context).unwrap(), []);
    let found = history.read(|r| r.find_topics("klausur", "venice", 5)).unwrap();
    let taken = history.write(|w| {
        let asked = w.running()?.expect("a conversation goes on").id;
        w.take_up_asked(&asked, &found[0].id, "venice")
    }).unwrap();
    assert_eq!(taken.conversation, id);
    let known = history.read(context).unwrap();
    assert!(known[0].0.contains("Übt Brüche. Laut Alex in Raum 12.") && known[0].0.contains("Kurz: Übt"), "{known:?}");
    assert_eq!(known[0].1, Some(true), "the summary may repeat Alex, so what comes from it is asked about");
    assert_eq!(known[1..], [("Was schreibt Alex zur Klausur?".into(), None), ("Alex schreibt: Raum 12".into(), Some(true))]);
    // and taken back, the model knows nothing of it
    history.write(|w| w.take_back()).unwrap();
    assert_eq!(history.read(context).unwrap(), []);
}

#[test]
fn without_an_answer_everything_stays_as_it_was_and_bad_answers_count() {
    let (history, script) = (History::in_memory().unwrap(), Script::default());
    let ids = ["Mathe", "Garten"].map(|q| talk(&history, q, &[Content::model("Ja.", false)]));
    let processed = |id: &str| history.read(|r| r.conversation(id)).unwrap().processed;
    // no credit left: one request, and none for the second conversation
    script.replies.lock().unwrap().push_back((402, json!({})));
    assert_eq!(history.conclude_due("venice", 3, |case| ask(&script, case)).unwrap(), 0);
    for _ in 0..3 {
        script.replies.lock().unwrap().push_back((200, json!({"choices": [{"message": {"content": "Das war Mathe."}}]})));
        script.files(0, "Garten", "Tomaten.");
        history.conclude_due("venice", 3, |case| ask(&script, case)).unwrap();
        script.replies.lock().unwrap().clear();
    }
    assert_eq!(ids.map(|id| processed(&id)), [Processed::GivenUp, Processed::Done]);
    let loose = history.read(|r| r.loose()).unwrap();
    assert_eq!(loose.iter().map(|(_, words)| words.as_deref()).collect::<Vec<_>>(), [Some("Mathe")]);
}
