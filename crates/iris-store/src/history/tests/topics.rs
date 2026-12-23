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

/// To file a conversation, its run reads the topics there are, whichever it lies in itself. While the model writes, what
/// they rest on is deleted or moved away. Whatever the run then wants to save, in that topic or in another, may bring it back.
#[test]
fn a_run_cannot_bring_back_what_it_read_in_a_topic() {
    type Way = (&'static str, fn(&mut Writer, &str, &str) -> Result<()>);
    let ways: [Way; 4] = [
        ("message", |w, told, _| {
            let first = w.page(Scope::Conversation(told), true, None, 9)?.messages[0].id.clone();
            w.forget_message(&first)
        }),
        ("conversation", |w, told, _| w.forget_conversation(told)),
        ("topic", |w, _, topic| w.forget_topic(topic)),
        ("moved, then deleted", |w, told, _| w.file(told, None)),
    ];
    for (way, change) in ways {
        for lies_in in ["none", "same", "other"] {
            let f = fixture();
            let (topic, other) = (f.new_topic(), f.new_topic());
            f.write(|w| w.rename_topic(&other, "Anderes")).unwrap();
            // the topic has heard of the secret from one conversation, and has another one
            let told = f.begin();
            f.say(&told, "Geheimnis");
            f.say(&told, "und mehr");
            f.write(|w| {
                w.end()?;
                let about = TopicDigest { id: &topic, title: "Geheimnis", summary: "Es geht um ein Geheimnis" };
                w.conclude(&w.conversation(&told)?, &Digest { summary: "Geheimnis", topic: Some(about) })
            })
            .unwrap();
            let id = ended(&f, "neu").id;
            let place = match lies_in {
                "none" => None,
                "same" => Some(topic.as_str()),
                _ => Some(other.as_str()),
            };
            // where its topic is deleted, it goes too, and there is nothing left to conclude
            if way == "topic" && lies_in == "same" {
                continue;
            }
            f.write(|w| w.file(&id, place)).unwrap();
            let (seen, read) = f.read(|r| Ok((r.conversation(&id)?, r.topic(&topic)?))).unwrap();
            f.write(|w| change(w, &told, &topic)).unwrap();
            for into in [&topic, &other] {
                let about = TopicDigest { id: into, title: read.title.as_deref().unwrap(), summary: read.summary.as_deref().unwrap() };
                let result = f.write(|w| w.conclude(&seen, &Digest { summary: "neu", topic: Some(about) }));
                assert!(matches!(result, Err(Error::Changed(_))), "{way}, {lies_in}: {result:?}");
            }
            if way == "moved, then deleted" {
                f.write(|w| w.forget_conversation(&told)).unwrap();
            }
            assert!(!f.on_disk("Geheimnis"), "{way}, {lies_in}");
            // read again, it can be concluded
            f.write(|w| w.conclude(&w.conversation(&id)?, &digest(&other, "Titel"))).unwrap();
        }
    }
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
