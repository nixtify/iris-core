//! Topics, and what the run after a conversation writes.

use super::*;
use crate::text::NameFault;

fn digest<'a>(topic: &'a str, title: &'a str) -> Digest<'a> {
    Digest { summary: "Kurz", topic: Some(TopicDigest { id: topic, title, summary: "Worum es geht" }) }
}

/// An ended conversation with one message.
fn ended(f: &Fixture, text: &str) -> Conversation {
    let id = f.begin();
    f.say(&id, text);
    f.write(|w| w.end()).unwrap();
    f.conversation(&id)
}

#[test]
fn the_run_files_and_sums_up() {
    let f = fixture();
    let seen = ended(&f, "Mathe");
    let topic = f
        .write(|w| {
            let topic = w.new_topic()?;
            w.conclude(&seen, &digest(&topic, " Matheklausur\n"))?;
            Ok(topic)
        })
        .unwrap();
    let after = f.conversation(&seen.id);
    assert_eq!((after.topic.as_deref(), after.summary.as_deref(), after.processed), (Some(topic.as_str()), Some("Kurz"), Processed::Done));
    let filed = f.topic(&topic);
    assert_eq!((filed.title.as_deref(), filed.summary.as_deref(), filed.named_by_user), (Some("Matheklausur"), Some("Worum es geht"), false));
    // a later run renames, and one whose title is none keeps the one there is
    for (title, expected) in [("Mathe bis Freitag", "Mathe bis Freitag"), (" \n", "Mathe bis Freitag")] {
        let seen = ended(&f, "mehr");
        f.write(|w| w.conclude(&seen, &digest(&topic, title))).unwrap();
        assert_eq!(f.topic(&topic).title.as_deref(), Some(expected));
    }
}

#[test]
fn a_run_without_a_topic_leaves_the_conversation_where_it_is() {
    let f = fixture();
    let topic = f.new_topic();
    f.write(|w| w.rename_topic(&topic, "Garten")).unwrap();
    let id = ended(&f, "Tomaten").id;
    f.write(|w| w.file(&id, Some(&topic))).unwrap();
    let seen = f.conversation(&id);
    f.write(|w| w.conclude(&seen, &Digest { summary: "Kurz", topic: None })).unwrap();
    assert_eq!((f.conversation(&id).topic, f.topic(&topic).summary), (Some(topic), None));
}

#[test]
fn a_title_of_the_person_stays() {
    let f = fixture();
    let topic = f.new_topic();
    f.write(|w| w.rename_topic(&topic, "  Mein Titel ")).unwrap();
    f.concluded("Mathe", &topic);
    let named = f.topic(&topic);
    assert_eq!((named.title.as_deref(), named.named_by_user), (Some("Mein Titel"), true));
    assert!(named.summary.is_some());
    f.write(|w| w.rename_topic(&topic, "Anders")).unwrap();
    assert_eq!(f.topic(&topic).title.as_deref(), Some("Anders"));
    for (title, fault) in [("  ", NameFault::Empty), ("a\nb", NameFault::ControlCharacter)] {
        assert!(matches!(f.write(|w| w.rename_topic(&topic, title)), Err(Error::Title(x)) if x == fault));
    }
    let long = f.write(|w| w.rename_topic(&topic, &"ü".repeat(MAX_TITLE + 1)));
    assert!(matches!(long, Err(Error::Title(NameFault::TooLong { max: MAX_TITLE }))));
    f.write(|w| w.rename_topic(&topic, &"ü".repeat(MAX_TITLE))).unwrap();
}

/// The model writes for seconds. What happens in the meantime wins.
#[test]
fn a_run_that_was_overtaken_keeps_nothing() {
    let f = fixture();
    let (topic, other) = (f.new_topic(), f.new_topic());
    let overtaken = |change: &dyn Fn(&mut Writer, &Conversation) -> Result<()>| {
        let id = f.begin();
        f.say(&id, "eins");
        f.say(&id, "zwei");
        f.write(|w| w.end()).unwrap();
        let seen = f.conversation(&id);
        f.write(|w| change(w, &seen)).unwrap();
        let result = f.write(|w| w.conclude(&seen, &digest(&topic, "Titel")));
        assert!(matches!(result, Err(Error::Changed(ref c)) if *c == id), "{result:?}");
        assert_eq!((f.conversation(&id).summary, f.topic(&topic).summary), (None, None));
    };
    overtaken(&|w, seen| {
        let first = w.page(Scope::Conversation(&seen.id), true, None, 9)?.messages[0].id.clone();
        w.forget_message(&first)
    });
    overtaken(&|w, seen| w.add(&seen.id, &Content::model("spät", false)).map(drop));
    overtaken(&|w, seen| w.file(&seen.id, Some(&other)));
}

/// It may have read the topic's old summary, which rests on what was deleted.
#[test]
fn a_run_for_a_neighbour_of_something_deleted_keeps_nothing_either() {
    let f = fixture();
    let topic = f.new_topic();
    let deleted = f.concluded("weg damit", &topic);
    let id = ended(&f, "bleibt").id;
    f.write(|w| w.file(&id, Some(&topic))).unwrap();
    let seen = f.conversation(&id);
    f.write(|w| w.forget_conversation(&deleted)).unwrap();
    assert!(matches!(f.write(|w| w.conclude(&seen, &digest(&topic, "Titel"))), Err(Error::Changed(_))));
}

#[test]
fn only_an_ended_conversation_is_concluded_or_given_up() {
    let f = fixture();
    let id = f.begin();
    f.say(&id, "Hallo");
    let running = f.conversation(&id);
    invalid(f.write(|w| w.conclude(&running, &Digest { summary: "Kurz", topic: None })), "conversation_processed");
    invalid(f.write(|w| w.give_up(&id)), "conversation_processed");
    f.write(|w| w.end()).unwrap();
    f.write(|w| w.give_up(&id)).unwrap();
    assert_eq!(f.conversation(&id).processed, Processed::GivenUp);
    missing(f.write(|w| w.give_up("weg")), Table::Conversation);
}

#[test]
fn a_summary_is_bounded() {
    let f = fixture();
    let seen = ended(&f, "Hallo");
    for (length, fits) in [(0, false), (4_000, true), (4_001, false)] {
        let summary = "ü".repeat(length);
        let topic = f.new_topic();
        let own = f.write(|w| w.conclude(&w.conversation(&seen.id)?, &Digest { summary: &summary, topic: None }));
        let about = TopicDigest { id: &topic, title: "x", summary: &summary };
        let filed = f.write(|w| w.conclude(&w.conversation(&seen.id)?, &Digest { summary: "Kurz", topic: Some(about) }));
        if fits {
            own.unwrap();
            filed.unwrap();
        } else {
            invalid(own, "conversation_summary");
            invalid(filed, "topic_summary");
        }
    }
}

#[test]
fn pinned_topics_come_first_then_the_latest() {
    let f = fixture();
    let [a, b, c] = ["a", "b", "c"].map(|text| {
        f.pass(10);
        let topic = f.new_topic();
        f.concluded(text, &topic);
        topic
    });
    let order = || f.read(|r| r.topics()).unwrap().into_iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(order(), [c.clone(), b.clone(), a.clone()]);
    f.write(|w| w.pin_topic(&a, true)).unwrap();
    f.write(|w| w.archive_topic(&b, true)).unwrap();
    assert_eq!(order(), [a.clone(), c.clone(), b.clone()]);
    assert!(f.topic(&a).pinned && f.topic(&b).archived);
    f.write(|w| w.pin_topic(&a, false)).unwrap();
    // something new is said in the oldest
    let id = f.begin();
    f.write(|w| w.file(&id, Some(&a))).unwrap();
    f.say(&id, "weiter");
    assert_eq!(order(), [a, c, b]);
    missing(f.write(|w| w.pin_topic("weg", true)), Table::Topic);
}

/// "Weiter bei: …" taken back: the conversation goes on, and the topic is as it was.
#[test]
fn taking_back_a_continued_topic_costs_it_nothing() {
    let f = fixture();
    let topic = f.new_topic();
    f.concluded("Mathe", &topic);
    let before = f.topic(&topic);
    f.pass(1_000);
    let id = f.begin();
    f.write(|w| w.file(&id, Some(&topic))).unwrap();
    f.say(&id, "Und noch was");
    assert_ne!(f.topic(&topic), before);
    f.write(|w| w.file(&id, None)).unwrap();
    assert_eq!(f.topic(&topic), before);
    assert_eq!(f.conversation(&id).topic, None);
    assert_eq!(f.texts(Scope::Topic(&topic)), ["Mathe"]);
}

#[test]
fn a_moved_conversation_takes_its_share_along() {
    let f = fixture();
    let (from, to) = (f.new_topic(), f.new_topic());
    let (stays, moves) = (f.concluded("bleibt", &from), f.concluded("zieht um", &from));
    f.concluded("war schon da", &to);
    f.write(|w| w.file(&moves, Some(&to))).unwrap();
    let left = f.topic(&from);
    assert_eq!((left.title, left.summary, left.last_active_at), (None, None, START), "it told of both");
    assert_eq!(f.conversation(&stays).processed, Processed::Open, "it gives the topic a new title and summary");
    assert_eq!(f.texts(Scope::Topic(&to)), ["zieht um", "war schon da"]);
    // a topic is as recent as what is in it
    f.pass(1_000);
    let new = f.new_topic();
    f.write(|w| w.rename_topic(&new, "Neu")).unwrap();
    f.write(|w| w.file(&moves, Some(&new))).unwrap();
    assert_eq!((f.topic(&new).last_active_at, f.topic(&to).last_active_at), (START + 1, START + 2));
    // the last one leaves: nothing of the topic is left, and nobody named it
    f.write(|w| w.file(&stays, None)).unwrap();
    missing(f.read(|r| r.topic(&from)), Table::Topic);
    missing(f.write(|w| w.file(&stays, Some("weg"))), Table::Topic);
}
