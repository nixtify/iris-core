//! Looking topics up, and conversations without one.

use super::*;

/// A topic with this title and summary, talked about with these providers.
fn topic(f: &Fixture, title: &str, summary: &str, receivers: &[&str]) -> String {
    let id = f.new_topic();
    f.write(|w| w.rename_topic(&id, title)).unwrap();
    for receiver in receivers {
        let talked = f.talked(receiver, title);
        f.write(|w| {
            let about = TopicDigest { id: &id, title, summary };
            w.conclude(&w.conversation(&talked)?, &Digest { summary, topic: Some(about) })
        })
        .unwrap();
    }
    id
}

#[test]
fn a_provider_only_knows_what_was_said_with_it_alone() {
    let f = fixture();
    let own = topic(&f, "Garten", "Tomaten", &["venice", "venice"]);
    let both = topic(&f, "Kreta", "Fähre", &["openrouter", "venice"]);
    let device = f.new_topic();
    f.concluded("Milch", &device);
    f.write(|w| w.rename_topic(&device, "Einkauf")).unwrap();
    let known = |receiver: &str| f.read(|r| r.known_to(receiver)).unwrap().into_iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(known("venice"), std::slice::from_ref(&own));
    assert!(known("openrouter").is_empty() && known("custom").is_empty());
    let receivers = |id: &str| f.read(|r| r.receivers(id)).unwrap();
    assert_eq!((receivers(&own), receivers(&both), receivers(&device)), (vec!["venice".into()], vec!["openrouter".into(), "venice".into()], vec![]));
    for id in [&own, &both, &device] {
        assert_eq!(f.read(|r| r.may_know(id, "venice")).unwrap(), *id == own);
    }
    missing(f.read(|r| r.receivers("weg")), Table::Topic);
    // what stayed on the device does not keep it from knowing the rest
    let said = f.begin();
    f.say(&said, "Und Dünger");
    f.write(|w| w.file(&said, Some(&own))).unwrap();
    assert_eq!(known("venice"), [own]);
}

#[test]
fn topics_are_found_by_the_words_of_title_and_summary() {
    let f = fixture();
    let exam = topic(&f, "Matheklausur", "Übt Brüche und Käsekästchen", &["venice"]);
    let trip = topic(&f, "Urlaub auf Kreta", "Fähre am Montag, Mathe ruht", &["venice"]);
    topic(&f, "Mathe mit anderem Anbieter", "geheim", &["openrouter"]);
    let find = |query: &str, count| f.read(|r| r.find_topics(query, "venice", count)).unwrap().into_iter().map(|t| if t.id == exam { "exam" } else if t.id == trip { "trip" } else { "other" }).collect::<Vec<_>>();
    assert_eq!(find("MATHE", 9), ["exam", "trip"], "the title counts more than the summary");
    assert_eq!(find("mathe", 1), ["exam"]);
    assert_eq!(find("Brüche, bitte", 9), ["exam"]);
    assert_eq!(find("kase", 9), ["exam"], "accents do not count");
    assert_eq!(find("Fähre Kreta Mathe", 9), ["trip", "exam"], "more words, further up");
    // a short word only counts where a word begins
    assert_eq!(find("mo", 9), ["trip"]);
    assert!(find("au", 9).contains(&"trip") && find("en", 9).is_empty());
    assert!(find("geheim", 9).is_empty());
    // without a word: the last one first
    for query in ["", " ?! "] {
        assert_eq!(find(query, 9), ["trip", "exam"]);
    }
}

#[test]
fn a_conversation_without_a_topic_goes_by_its_first_words() {
    let f = fixture();
    let add = |id: &str, content: &Content| f.write(|w| w.add(id, content)).map(drop).unwrap();
    let asked = f.talked("venice", " Wie wird\ndas Wetter? ");
    let read_out = f.begin();
    add(&read_out, &Content::phone("Alex schreibt: bis gleich", "notification.read"));
    f.pass(1);
    let timer = f.begin();
    add(&timer, &Content::tool("timer.set", json!({"seconds": 60})));
    add(&timer, &Content::phone("Timer läuft.", "timer.set"));
    f.pass(1);
    let long = f.begin();
    add(&long, &Content::phone("Timer fertig.", "timer.set"));
    add(&long, &Content::person("Wort ".repeat(40)));
    f.concluded("Mathe", &f.new_topic());
    f.begin();
    let loose = f.read(|r| r.loose()).unwrap();
    let words: Vec<_> = loose.iter().map(|(c, words)| (c.id.as_str(), words.as_deref())).collect();
    let cut = "Wort ".repeat(16);
    let expected = [(long.as_str(), Some(cut.trim())), (timer.as_str(), Some("Timer läuft.")), (read_out.as_str(), None), (asked.as_str(), Some("Wie wird das Wetter?"))];
    assert_eq!(words, expected);
}

#[test]
fn a_conversation_moves_to_a_new_topic_at_once_or_not_at_all() {
    let f = fixture();
    let id = f.talked("venice", "Tomaten");
    assert!(matches!(f.write(|w| w.file_in_new(&id, "  ")), Err(Error::Title(_))));
    missing(f.write(|w| w.file_in_new("weg", "Garten")), Table::Conversation);
    assert!(f.read(|r| r.topics()).unwrap().is_empty());
    let topic = f.write(|w| w.file_in_new(&id, " Garten ")).unwrap();
    let new = f.topic(&topic);
    assert_eq!((new.title.as_deref(), new.named_by_user, f.conversation(&id).topic), (Some("Garten"), true, Some(topic)));
    assert!(f.read(|r| r.loose()).unwrap().is_empty());
}
