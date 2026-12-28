//! Taking a topic up again, what the model then gets to know, and taking that back.

use super::*;

const VENICE: Option<&str> = Some("venice");

/// A topic that was talked about with `receiver`, once per text, and what was summed up.
fn topic(f: &Fixture, receiver: &str, texts: &[&str]) -> String {
    let topic = f.new_topic();
    for text in texts {
        let id = f.talked(receiver, text);
        f.write(|w| conclude(w, &id, &topic)).unwrap();
    }
    topic
}

/// The model takes `topic` up, asked about it in the conversation that goes on.
fn asked(w: &mut Writer, topic: &str) -> Result<TakenUp> {
    let conversation = w.running()?.map(|c| c.id).unwrap_or_default();
    w.take_up_asked(&conversation, topic, "venice")
}

fn taken(f: &Fixture) -> Option<(String, By)> {
    f.read(|r| r.taken_up()).unwrap().map(|t| (t.topic.id, t.by))
}

fn running(f: &Fixture) -> Conversation {
    f.read(|r| r.running()).unwrap().unwrap()
}

fn recall(f: &Fixture, receiver: &str) -> Option<Recall> {
    f.read(|r| r.recall(receiver)).unwrap()
}

fn next(f: &Fixture, receiver: Option<&str>, text: &str) -> String {
    f.write(|w| {
        let id = w.go_on(receiver)?.id;
        w.add(&id, &Content::person(text))?;
        Ok(id)
    })
    .unwrap()
}

#[test]
fn the_person_goes_on_in_a_new_conversation_and_can_go_back() {
    let f = fixture();
    let exam = topic(&f, "venice", &["Mathe"]);
    let weather = next(&f, VENICE, "Wetter");
    let up = f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    assert_eq!((up.topic.id.as_str(), up.by), (exam.as_str(), By::Person));
    assert_eq!((running(&f).id, running(&f).topic), (up.conversation.clone(), Some(exam.clone())));
    let before = f.conversation(&weather);
    assert!(before.ended_at.is_some() && before.topic.is_none(), "what was said before stays where it is");
    // taken back before anything was said: as if nothing had been
    f.write(|w| w.take_back()).unwrap();
    assert_eq!((running(&f).id, taken(&f)), (weather.clone(), None));
    missing(f.read(|r| r.conversation(&up.conversation)), Table::Conversation);
    assert_eq!(next(&f, VENICE, "Und morgen?"), weather);
    // and after something was said: it stays, without the topic
    f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    let said = next(&f, VENICE, "Bruchrechnen");
    assert_eq!(f.conversation(&said).topic, Some(exam.clone()));
    f.write(|w| w.take_back()).unwrap();
    assert_eq!((running(&f).id, running(&f).topic, taken(&f), recall(&f, "venice")), (said, None, None, None));
    assert_eq!(f.texts(Scope::Topic(&exam)), ["Mathe", "Zu Mathe"]);
    f.write(|w| w.take_back()).unwrap();
    assert_sound(&f.raw());
}

#[test]
fn the_model_takes_the_conversation_along() {
    let f = fixture();
    let (exam, garden) = (topic(&f, "venice", &["Mathe"]), topic(&f, "venice", &["Tomaten"]));
    let id = next(&f, VENICE, "Was war mit der Klausur?");
    let first = f.write(|w| asked(w, &exam)).unwrap();
    assert_eq!((first.conversation.as_str(), taken(&f)), (id.as_str(), Some((exam.clone(), By::Model))));
    let second = f.write(|w| asked(w, &garden)).unwrap();
    assert_ne!(first.id, second.id);
    assert_eq!(running(&f).topic, Some(garden.clone()));
    f.write(|w| w.take_back()).unwrap();
    assert_eq!((running(&f).id, running(&f).topic, recall(&f, "venice")), (id, Some(exam), None), "back in the topic before");
    assert_eq!(f.texts(Scope::Topic(&garden)), ["Tomaten", "Zu Tomaten"]);
}

/// The model names an id. It must not get at what another provider was told, or at what never left the device.
#[test]
fn the_model_cannot_take_up_what_its_provider_does_not_know() {
    let f = fixture();
    let (other, mixed, device) = (topic(&f, "openrouter", &["Mathe"]), topic(&f, "openrouter", &["Kreta"]), f.new_topic());
    let own = f.talked("venice", "Fähre");
    f.write(|w| w.file(&own, Some(&mixed))).unwrap();
    f.concluded("Milch", &device);
    let id = next(&f, VENICE, "Hallo");
    for topic in [other.as_str(), &mixed, &device, "weg"] {
        missing(f.write(|w| asked(w, topic)), Table::Topic);
    }
    assert_eq!((running(&f).id, running(&f).topic, taken(&f)), (id, None, None));
}

#[test]
fn the_model_gets_to_know_the_summaries_and_the_last_messages() {
    let f = fixture();
    let exam = topic(&f, "venice", &["Brüche", "Prozente"]);
    // later than both, but it stayed on the device
    let device = f.begin();
    f.say(&device, "Nur für mich");
    f.write(|w| w.file(&device, Some(&exam))).unwrap();
    f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    let known = recall(&f, "venice").unwrap();
    let about = format!("Thema: {exam}");
    assert_eq!(known.topic.summary.as_deref(), Some(about.as_str()));
    let last = known.last.unwrap();
    assert_eq!(last.summary, Some(format!("Kurz: {}", last.id)));
    let texts = |messages: Vec<Message>| messages.into_iter().map(|m| m.content.text).collect::<Vec<_>>();
    assert_eq!(texts(known.messages), ["Prozente", "Zu Prozente"]);
    assert!(!known.informed);
    // what is said now is no part of what was said before
    next(&f, VENICE, "Weiter");
    assert_eq!(texts(recall(&f, "venice").unwrap().messages), ["Prozente", "Zu Prozente"]);
    // only the last messages, and only what the chat shows
    let long = f.write(|w| {
        w.begin()?;
        let id = w.take_up(&exam, VENICE)?.conversation;
        w.send_to(&id, "venice")?;
        for n in 0..10 {
            let asked = w.add(&id, &Content::person(n.to_string()))?.place;
            w.add(&id, &Content::tool("timer.set", json!({})))?;
            w.add(&id, &Content { answers: Some(asked), ..Content::model(format!("Zu {n}"), false) })?;
        }
        w.end()?;
        w.take_up(&exam, VENICE)?;
        Ok(id)
    });
    let known = recall(&f, "venice").unwrap();
    assert_eq!(known.last.unwrap().id, long.unwrap());
    let latest = (10 - MAX_RECALLED / 2..10).flat_map(|n| [n.to_string(), format!("Zu {n}")]);
    assert_eq!(texts(known.messages), latest.collect::<Vec<_>>());
}

#[test]
fn a_summary_repeats_others_as_soon_as_one_answer_under_it_did() {
    let f = fixture();
    let exam = topic(&f, "venice", &["Mathe"]);
    let informed = || f.read(|r| r.informed(&exam)).unwrap();
    let add = |content: &Content| {
        let id = f.talked("venice", "mehr");
        f.write(|w| {
            w.file(&id, Some(&exam))?;
            w.add(&id, content)
        })
        .unwrap()
        .id
    };
    add(&Content::phone("Alex hat angerufen", "timer.set"));
    assert!(!informed(), "of the phone's answer a summary only knows the action");
    let quote = add(&Content::model("Alex schreibt: komm", true));
    assert!(informed());
    f.write(|w| w.forget_message(&quote)).unwrap();
    assert!(!informed());
    add(&Content { informed: None, ..Content::model("Wer weiß", false) });
    assert!(informed(), "nobody knows, which counts as true");
}

/// The person was asked about one provider and agreed to that one.
#[test]
fn what_another_provider_knows_goes_only_to_the_one_the_person_agreed_to() {
    let f = fixture();
    let exam = topic(&f, "openrouter", &["Mathe"]);
    let up = f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    assert_eq!(recall(&f, "venice").unwrap().messages.len(), 2);
    assert_eq!(recall(&f, "custom"), None);
    // they change the provider before they say something: another conversation, without the topic
    let id = next(&f, Some("custom"), "Weiter");
    assert_ne!(id, up.conversation);
    assert_eq!((taken(&f), f.conversation(&id).topic), (None, None));
    // nobody was asked
    f.write(|w| w.take_up(&exam, None)).unwrap();
    assert_eq!(recall(&f, "venice"), None);
    // what the phone does alone tells nobody anything
    f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    let id = next(&f, None, "Timer");
    assert_eq!((next(&f, VENICE, "Weiter"), taken(&f).is_some()), (id, true));
}

#[test]
fn a_topic_is_taken_up_until_the_conversation_ends() {
    let f = fixture();
    let exam = topic(&f, "venice", &["Mathe"]);
    let up = || f.write(|w| w.take_up(&exam, VENICE)).unwrap().conversation;
    // a pause, as it is noticed when the app is opened
    up();
    next(&f, VENICE, "eins");
    f.pass(PAUSE_MS);
    f.write(|w| w.end_idle()).unwrap();
    assert!(taken(&f).is_some());
    f.pass(1);
    f.write(|w| w.end_idle()).unwrap();
    assert_eq!((taken(&f), f.read(|r| r.running()).unwrap()), (None, None));
    f.write(|w| w.end_idle()).unwrap();
    // a new conversation
    up();
    f.begin();
    assert_eq!(taken(&f), None);
    // the topic goes, and with it what was just said in it
    up();
    let said = next(&f, VENICE, "zwei");
    f.write(|w| w.forget_topic(&exam)).unwrap();
    assert_eq!((taken(&f), f.read(|r| r.running()).unwrap()), (None, None));
    missing(f.read(|r| r.conversation(&said)), Table::Conversation);
    f.write(|w| w.take_back()).unwrap();
    assert_sound(&f.raw());
}

#[test]
fn moving_the_conversation_by_hand_lets_go_of_the_topic() {
    let f = fixture();
    let (exam, garden) = (topic(&f, "venice", &["Mathe"]), topic(&f, "venice", &["Tomaten"]));
    f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    let id = next(&f, VENICE, "Dünger");
    f.write(|w| w.file(&id, Some(&garden))).unwrap();
    assert_eq!((taken(&f), running(&f).topic, recall(&f, "venice")), (None, Some(garden), None));
}

#[test]
fn a_second_topic_before_anything_was_said_goes_back_to_the_same_conversation() {
    let f = fixture();
    let (exam, garden) = (topic(&f, "venice", &["Mathe"]), topic(&f, "venice", &["Tomaten"]));
    let weather = next(&f, VENICE, "Wetter");
    let first = f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    let second = f.write(|w| w.take_up(&garden, VENICE)).unwrap();
    assert_eq!(first.conversation, second.conversation);
    f.write(|w| w.take_back()).unwrap();
    assert_eq!((running(&f).id, running(&f).topic), (weather.clone(), None));
    // where it came from is deleted meanwhile
    f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    f.write(|w| w.forget_conversation(&weather)).unwrap();
    f.write(|w| w.take_back()).unwrap();
    assert_eq!(running(&f).topic, None);
}

/// The run after the conversation that ended for the topic may be under way.
#[test]
fn going_back_outdates_the_run_that_had_begun() {
    let f = fixture();
    let exam = topic(&f, "venice", &["Mathe"]);
    let weather = next(&f, VENICE, "Wetter");
    f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    let seen = f.conversation(&weather);
    f.write(|w| w.take_back()).unwrap();
    let late = f.write(|w| w.conclude(&seen, &Digest { summary: "Kurz", topic: None }));
    assert!(matches!(late, Err(Error::Changed(_))), "{late:?}");
}

#[test]
fn a_topic_that_is_taken_up_is_not_taken_up_again() {
    let f = fixture();
    let exam = topic(&f, "venice", &["Mathe"]);
    let first = f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    next(&f, VENICE, "Brüche");
    assert_eq!(f.write(|w| w.take_up(&exam, VENICE)).unwrap().id, first.id);
    assert_eq!(f.write(|w| asked(w, &exam)).unwrap().id, first.id);
    // after the pause it is another time
    f.pass(PAUSE_MS + 1);
    assert_ne!(f.write(|w| w.take_up(&exam, VENICE)).unwrap().conversation, first.conversation);
}

/// The person agreed to pass on what was said until then. What is moved there afterwards nobody was asked about.
#[test]
fn what_another_provider_knows_is_not_passed_on_because_it_was_moved_there_later() {
    let f = fixture();
    let exam = topic(&f, "venice", &["Mathe"]);
    let other = f.talked("openrouter", "Kreta");
    f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    assert!(recall(&f, "venice").is_some());
    f.write(|w| w.file(&other, Some(&exam))).unwrap();
    assert_eq!(recall(&f, "venice"), None);
    f.write(|w| w.file(&other, None)).unwrap();
    assert!(recall(&f, "venice").is_some());
    // a topic nobody was told about yet: only its title goes along, also before the first word is sent
    let device = f.concluded("Milch", &f.new_topic());
    let shopping = f.conversation(&device).topic.unwrap();
    f.write(|w| w.take_up(&shopping, VENICE)).unwrap();
    let known = recall(&f, "venice").unwrap();
    assert_eq!((known.topic.id, known.last, known.messages), (shopping, None, vec![]));
}

/// The answer of the model can come when the person has gone on elsewhere. Its take-up must not move that conversation.
#[test]
fn the_model_takes_a_topic_up_only_in_the_conversation_of_its_request() {
    let f = fixture();
    let exam = topic(&f, "venice", &["Mathe"]);
    let asked_in = next(&f, VENICE, "Und Mathe?");
    f.write(|w| w.begin()).unwrap();
    let other = next(&f, VENICE, "Wetter");
    let late = f.write(|w| w.take_up_asked(&asked_in, &exam, "venice"));
    assert!(matches!(late, Err(Error::Changed(_))), "{late:?}");
    let other_provider = f.write(|w| {
        w.send_to(&other, "openrouter")?;
        w.take_up_asked(&other, &exam, "venice")
    });
    assert!(matches!(other_provider, Err(Error::OtherReceiver(_))), "{other_provider:?}");
    assert_eq!((f.conversation(&other).topic, taken(&f)), (None, None));
}

#[test]
fn a_request_that_failed_is_not_the_last_conversation() {
    let f = fixture();
    let exam = topic(&f, "venice", &["Brüche"]);
    let failed = f.write(|w| {
        let id = w.go_on(VENICE)?.id;
        w.send_to(&id, "venice")?;
        w.add(&id, &Content::person("Und Prozente?"))?;
        w.file(&id, Some(&exam))?;
        w.end()?;
        Ok(id)
    });
    f.pass(1);
    f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    let known = recall(&f, "venice").unwrap();
    assert_ne!(known.last.map(|c| c.id), failed.ok());
    assert_eq!(known.messages.len(), 2);
}

/// Something of another provider came into the topic. Asked again and agreed, the person gets what they agreed to.
#[test]
fn agreeing_again_brings_the_topic_back() {
    let f = fixture();
    let exam = topic(&f, "venice", &["Mathe"]);
    let other = f.talked("openrouter", "Kreta");
    let up = f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    f.write(|w| w.file(&other, Some(&exam))).unwrap();
    assert_eq!(recall(&f, "venice"), None, "nobody was asked about this");
    let again = f.write(|w| w.take_up(&exam, VENICE)).unwrap();
    assert_eq!((again.id, again.conversation), (up.id, up.conversation));
    assert!(recall(&f, "venice").is_some());
}
