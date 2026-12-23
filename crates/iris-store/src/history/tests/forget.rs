//! Deleting: what goes along and what stays. That nothing is left in the file is in `traces`.

use super::*;

#[test]
fn a_message_takes_the_summaries_along() {
    let f = fixture();
    let topic = f.new_topic();
    let first = f.concluded("eins", &topic);
    let last = f.concluded("zwei", &topic);
    let aside = f.new_topic();
    f.concluded("anderes", &aside);
    let untouched = f.topic(&aside);
    let more = f.write(|w| w.add(&first, &Content::person("noch was"))).unwrap();
    f.write(|w| conclude(w, &first, &topic)).unwrap();
    f.write(|w| w.forget_message(&more.id)).unwrap();

    assert_eq!(f.texts(Scope::Conversation(&first)), ["eins"]);
    let (first, last, topic) = (f.conversation(&first), f.conversation(&last), f.topic(&topic));
    assert_eq!((first.summary, first.processed), (None, Processed::Open));
    assert_eq!((topic.title, topic.summary), (None, None));
    // the other conversation did not say it
    assert!(last.summary.is_some());
    assert_eq!(f.topic(&aside), untouched);
    missing(f.write(|w| w.forget_message(&more.id)), Table::Message);
}

#[test]
fn the_title_of_the_person_and_a_given_up_run_stay() {
    let f = fixture();
    let topic = f.new_topic();
    f.write(|w| w.rename_topic(&topic, "Garten")).unwrap();
    let id = f.concluded("Tomaten", &topic);
    let more = f.write(|w| w.add(&id, &Content::person("Gurken"))).unwrap();
    f.write(|w| w.give_up(&id)).unwrap();
    f.write(|w| w.forget_message(&more.id)).unwrap();
    let left = f.topic(&topic);
    assert_eq!((left.title.as_deref(), left.summary), (Some("Garten"), None));
    assert_eq!((f.conversation(&id).summary, f.conversation(&id).processed), (None, Processed::GivenUp));
}

#[test]
fn a_conversation_without_a_topic_is_summed_up_again() {
    let f = fixture();
    let id = f.begin();
    let said = f.say(&id, "eins");
    f.say(&id, "zwei");
    f.write(|w| {
        w.end()?;
        w.conclude(&w.conversation(&id)?, &Digest { summary: "eins und zwei", topic: None })
    })
    .unwrap();
    f.write(|w| w.forget_message(&said.id)).unwrap();
    assert_eq!((f.conversation(&id).summary, f.conversation(&id).processed), (None, Processed::Open));
}

/// One run is enough to give the topic a new title and summary: the one after the latest conversation that is left.
#[test]
fn only_the_latest_conversation_left_is_due_again() {
    let f = fixture();
    let topic = f.new_topic();
    let [first, second, third] = ["eins", "zwei", "drei"].map(|text| f.concluded(text, &topic));
    f.write(|w| w.forget_conversation(&third)).unwrap();
    assert_eq!((f.conversation(&first).processed, f.conversation(&second).processed), (Processed::Done, Processed::Open));
    assert!(f.conversation(&first).summary.is_some());
}

/// One that goes on has told its topic nothing yet, and stays when it is empty: the answer may be on its way.
#[test]
fn a_message_of_the_running_conversation() {
    let f = fixture();
    let topic = f.new_topic();
    f.concluded("Mathe", &topic);
    let before = f.topic(&topic);
    f.pass(1_000);
    let id = f.begin();
    f.write(|w| w.file(&id, Some(&topic))).unwrap();
    let said = f.say(&id, "Ups");
    f.write(|w| w.forget_message(&said.id)).unwrap();
    assert_eq!(f.topic(&topic), before);
    assert_eq!(f.conversation(&id).last_at, None);
    f.write(|w| w.add(&id, &Content::model("Ja?", false))).unwrap();
}

#[test]
fn an_ended_conversation_goes_with_its_last_message() {
    let f = fixture();
    let topic = f.new_topic();
    let id = f.concluded("Hallo", &topic);
    let said = f.read(|r| r.page(Scope::Everything, true, None, 1)).unwrap().messages.remove(0);
    f.write(|w| w.forget_message(&said.id)).unwrap();
    missing(f.read(|r| r.conversation(&id)), Table::Conversation);
    missing(f.read(|r| r.topic(&topic)), Table::Topic);
}

#[test]
fn a_conversation_goes_with_everything_in_it() {
    let f = fixture();
    let topic = f.new_topic();
    let first = f.concluded("eins", &topic);
    f.pass(1_000);
    let second = f.concluded("zwei", &topic);
    f.write(|w| w.forget_conversation(&second)).unwrap();
    assert_eq!(f.texts(Scope::Everything), ["eins"]);
    assert!(f.found("zwei").is_empty());
    let left = f.topic(&topic);
    assert_eq!((left.title, left.summary, left.last_active_at), (None, None, START));
    assert_eq!(f.conversation(&first).processed, Processed::Open);
    missing(f.write(|w| w.forget_conversation(&second)), Table::Conversation);

    f.write(|w| w.rename_topic(&topic, "Garten")).unwrap();
    f.write(|w| w.forget_conversation(&first)).unwrap();
    assert_eq!(f.topic(&topic).title.as_deref(), Some("Garten"), "the person made it");
    // also the one that goes on
    let running = f.begin();
    f.say(&running, "drei");
    f.write(|w| w.forget_conversation(&running)).unwrap();
    assert_eq!(f.read(|r| r.running()).unwrap(), None);
}

#[test]
fn a_topic_goes_with_its_conversations_and_no_others() {
    let f = fixture();
    let (topic, other) = (f.new_topic(), f.new_topic());
    let gone = [f.concluded("eins", &topic), f.concluded("zwei", &topic)];
    f.concluded("bleibt", &other);
    let kept = f.topic(&other);
    f.write(|w| w.forget_topic(&topic)).unwrap();
    assert_eq!(f.texts(Scope::Everything), ["bleibt"]);
    assert_eq!(f.read(|r| r.topics()).unwrap(), [kept]);
    for id in gone {
        missing(f.read(|r| r.conversation(&id)), Table::Conversation);
    }
    missing(f.write(|w| w.forget_topic(&topic)), Table::Topic);
}

#[test]
fn everything_goes() {
    let f = fixture();
    let topic = f.new_topic();
    f.write(|w| w.rename_topic(&topic, "Garten")).unwrap();
    f.concluded("Tomaten", &topic);
    let id = f.begin();
    f.say(&id, "Gurken");
    f.write(|w| w.forget_everything()).unwrap();
    assert!(f.texts(Scope::Everything).is_empty());
    assert!(f.read(|r| Ok(r.topics()?.is_empty() && r.running()?.is_none() && r.conversations(None)?.is_empty())).unwrap());
    for word in ["Garten", "Tomaten", "Gurken", &topic, &id] {
        assert!(!f.on_disk(word), "{word}");
    }
    assert_sound(&f.raw());
    f.say(&f.begin(), "neu");
    assert_eq!(f.found("neu").len(), 1);
}
