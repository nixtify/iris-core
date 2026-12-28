//! The run after a conversation, with a function in place of the model.

use super::*;
use std::cell::RefCell;

fn made(topic: Option<&str>, title: &str) -> Made {
    Made { summary: "Kurz".into(), topic: Some(MadeTopic { id: topic.map(str::to_string), title: title.into(), summary: "Worum es geht".into() }) }
}

fn run(f: &Fixture, ask: impl FnMut(&Case) -> std::result::Result<Made, Fault>) -> usize {
    f.conclude_due("venice", 3, ask).unwrap()
}

fn processed(f: &Fixture, id: &str) -> Processed {
    f.conversation(id).processed
}

#[test]
fn a_conversation_gets_a_new_topic_or_one_that_is_there() {
    let f = fixture();
    let first = f.talked("venice", "Mathe");
    assert_eq!(run(&f, |case| {
        assert_eq!(case.place, Place::Open(vec![]));
        assert_eq!(case.messages.iter().map(|m| m.content.text.as_str()).collect::<Vec<_>>(), ["Mathe", "Zu Mathe"]);
        Ok(made(None, "Matheklausur"))
    }), 1);
    let topic = f.conversation(&first).topic.unwrap();
    assert_eq!((f.topic(&topic).title.as_deref(), f.conversation(&first).summary.as_deref()), (Some("Matheklausur"), Some("Kurz")));
    let second = f.talked("venice", "Brüche");
    assert_eq!(run(&f, |case| {
        assert_eq!(case.conversation.id, second);
        let Place::Open(topics) = &case.place else { panic!("{:?}", case.place) };
        Ok(made(Some(&topics[0].id), "Matheklausur"))
    }), 1);
    assert_eq!((f.conversation(&second).topic, f.read(|r| r.topics()).unwrap().len()), (Some(topic), 1));
    assert_eq!(run(&f, |_| panic!("nothing is due")), 0);
}

#[test]
fn only_what_was_said_with_this_provider_is_read() {
    let f = fixture();
    f.talked("openrouter", "Kreta");
    let device = f.begin();
    f.say(&device, "Nur für mich");
    f.write(|w| w.end()).unwrap();
    let running = f.begin();
    f.write(|w| w.send_to(&running, "venice")).unwrap();
    let asked = f.asks(&running, "noch dabei");
    f.answers(&running, asked, Content::model("Ja", false));
    assert_eq!(run(&f, |case| panic!("{case:?}")), 0);
    // nor does it hear of topics others know
    f.conclude_due("openrouter", 3, |_| Ok(made(None, "Kreta"))).unwrap();
    f.write(|w| w.end()).unwrap();
    assert_eq!(run(&f, |case| {
        assert_eq!(case.place, Place::Open(vec![]));
        Ok(made(None, "Neu"))
    }), 1);
    assert_eq!(processed(&f, &device), Processed::Open);
}

#[test]
fn a_topic_somebody_chose_stays() {
    let f = fixture();
    let id = f.talked("venice", "Tomaten");
    let garden = f.write(|w| w.file_in_new(&id, "Garten")).unwrap();
    assert_eq!(run(&f, |case| {
        let Place::Fixed { topic, others } = &case.place else { panic!("{:?}", case.place) };
        assert_eq!((&topic.id, others.len()), (&garden, 0));
        Ok(made(Some("egal"), "Anderer Titel"))
    }), 1);
    let topic = f.topic(&garden);
    assert_eq!((topic.title.as_deref(), topic.summary.as_deref(), f.conversation(&id).topic), (Some("Garten"), Some("Worum es geht"), Some(garden)));
}

/// The person moves a conversation to a topic that another provider was told about.
#[test]
fn a_topic_the_provider_must_not_know_is_neither_shown_nor_changed() {
    let f = fixture();
    let other = f.talked("openrouter", "Kreta");
    f.conclude_due("openrouter", 3, |_| Ok(made(None, "Kreta"))).unwrap();
    let trip = f.conversation(&other).topic.unwrap();
    let before = f.topic(&trip);
    let id = f.talked("venice", "Fähre");
    f.write(|w| w.file(&id, Some(&trip))).unwrap();
    assert_eq!(run(&f, |case| {
        assert_eq!(case.place, Place::Untold);
        Ok(made(None, "Fähre"))
    }), 1);
    assert_eq!((f.conversation(&id).topic, f.conversation(&id).summary.as_deref()), (Some(trip.clone()), Some("Kurz")));
    assert_eq!((f.topic(&trip).title, f.topic(&trip).summary), (before.title, before.summary));
}

#[test]
fn at_most_so_many_at_a_time_the_oldest_first() {
    let f = fixture();
    let ids = ["a", "b", "c", "d", "e"].map(|text| f.talked("venice", text));
    let asked = RefCell::new(Vec::new());
    let ask = |case: &Case| {
        asked.borrow_mut().push(case.conversation.id.clone());
        Ok(made(None, "Titel"))
    };
    assert_eq!((run(&f, ask), run(&f, ask)), (3, 2));
    assert_eq!(*asked.borrow(), ids);
}

#[test]
fn three_unusable_answers_and_it_is_given_up_until_something_new_is_said() {
    let f = fixture();
    let id = f.talked("venice", "Mathe");
    let bad: [std::result::Result<Made, Fault>; 5] = [
        Err(Fault::Unusable),
        Ok(Made { summary: "Kurz".into(), topic: None }),
        Ok(made(Some("gibt es nicht"), "Titel")),
        Ok(made(None, " \n")),
        Ok(Made { summary: "ü".repeat(4_001), ..made(None, "Titel") }),
    ];
    for answers in [&bad[..3], &bad[2..]] {
        for (n, answer) in answers.iter().enumerate() {
            assert_eq!(processed(&f, &id), Processed::Open, "{n}");
            assert_eq!(run(&f, |_| answer.clone()), 0);
        }
        assert_eq!(processed(&f, &id), Processed::GivenUp);
        assert_eq!(run(&f, |_| panic!("given up")), 0);
        assert!(f.read(|r| r.topics()).unwrap().is_empty(), "no empty topic is left behind");
        assert_eq!(f.read(|r| r.loose()).unwrap()[0].1.as_deref(), Some("Mathe"));
        // an answer that comes late
        f.write(|w| w.add(&id, &Content::model("Noch etwas", false))).unwrap();
    }
    assert_eq!(run(&f, |_| Ok(made(None, "Titel"))), 1);
}

#[test]
fn no_answer_is_no_failure_and_ends_the_round() {
    let f = fixture();
    let ids = ["a", "b"].map(|text| f.talked("venice", text));
    for _ in 0..5 {
        let mut asked = 0;
        assert_eq!(run(&f, |_| {
            asked += 1;
            Err(Fault::Unanswered)
        }), 0);
        assert_eq!(asked, 1);
    }
    assert_eq!(ids.map(|id| processed(&f, &id)), [Processed::Open; 2]);
}

#[test]
fn it_begins_anew_when_something_changed_meanwhile() {
    let f = fixture();
    let id = f.talked("venice", "Geheimnis");
    let again = f.asks(&id, "Noch eins");
    f.answers(&id, again, Content::model("Ja", false));
    let mut read = Vec::new();
    assert_eq!(run(&f, |case| {
        read.push(case.messages.len());
        if read.len() == 1 {
            f.write(|w| w.forget_message(&case.messages[0].id)).unwrap();
        }
        Ok(made(None, "Titel"))
    }), 1);
    assert_eq!((read, processed(&f, &id)), (vec![4, 2], Processed::Done));
    // when that does not end, it waits for the next time and nothing is counted
    let busy = f.talked("venice", "Mathe");
    for _ in 0..4 {
        let mut asked = 0;
        assert_eq!(run(&f, |_| {
            asked += 1;
            f.write(|w| w.add(&busy, &Content::model("spät", false))).unwrap();
            if asked % 2 == 0 { Err(Fault::Unusable) } else { Ok(made(None, "Titel")) }
        }), 0);
        assert!(asked <= 3);
    }
    assert_eq!(processed(&f, &busy), Processed::Open);
    // deleted or reopened while the model writes: nothing to do any more
    assert_eq!(run(&f, |_| {
        f.write(|w| w.forget_conversation(&busy)).unwrap();
        Ok(made(None, "Titel"))
    }), 0);
    missing(f.read(|r| r.conversation(&busy)), Table::Conversation);
}

#[test]
fn a_topic_that_lost_its_summary_is_summed_up_from_its_conversations() {
    let f = fixture();
    let ids = ["a", "b", "c"].map(|text| f.talked("venice", text));
    let topic = f.write(|w| w.file_in_new(&ids[0], "Garten")).unwrap();
    for id in &ids[1..] {
        f.write(|w| w.file(id, Some(&topic))).unwrap();
    }
    let sum_up = |case: &Case| Ok(Made { summary: format!("Kurz {}", case.messages[0].content.text), ..made(None, "Garten") });
    assert_eq!(run(&f, sum_up), 3);
    f.write(|w| w.forget_conversation(&ids[0])).unwrap();
    assert_eq!(f.topic(&topic).summary, None);
    assert_eq!(run(&f, |case| {
        let Place::Fixed { others, .. } = &case.place else { panic!("{:?}", case.place) };
        assert_eq!((case.conversation.id.as_str(), others.as_slice()), (ids[2].as_str(), &["Kurz b".to_string()][..]));
        sum_up(case)
    }), 1);
}

/// The person moves a conversation that was summed up already.
#[test]
fn the_topic_it_is_moved_to_hears_of_it() {
    let f = fixture();
    let (mathe, garden) = (f.talked("venice", "Mathe"), f.talked("venice", "Tomaten"));
    assert_eq!(run(&f, |case| Ok(made(None, &case.messages[0].content.text))), 2);
    let garden = f.conversation(&garden).topic.unwrap();
    f.write(|w| w.file(&mathe, Some(&garden))).unwrap();
    assert_eq!(run(&f, |case| {
        assert_eq!(case.conversation.id, mathe);
        assert!(matches!(&case.place, Place::Fixed { topic, .. } if topic.summary.is_some()));
        Ok(made(None, "Tomaten"))
    }), 1);
    // out of every topic, it stays out
    f.write(|w| w.file(&mathe, None)).unwrap();
    run(&f, |case| {
        assert_ne!(case.conversation.id, mathe);
        Ok(made(None, "Tomaten"))
    });
    assert_eq!(f.conversation(&mathe).topic, None);
}

/// In one topic stands what somebody else wrote. A run that reads about it may carry that into the topic it writes about.
#[test]
fn a_run_that_reads_words_of_others_passes_the_mark_on() {
    let f = fixture();
    let quote = f.talked("venice", "Was schreibt Alex?");
    f.write(|w| w.add(&quote, &Content::model("Alex schreibt: komm", true))).unwrap();
    let file = |title: &str| run(&f, |_| Ok(made(None, title)));
    let informed = |id: &str| f.read(|r| r.informed(&r.conversation(id)?.topic.unwrap())).unwrap();
    let before = f.talked("venice", "Garten");
    f.write(|w| w.file_in_new(&before, "Garten")).unwrap();
    file("Alex");
    assert!(informed(&quote) && !informed(&before), "its topic was settled, so it read of no other");
    let after = f.talked("venice", "Mathe");
    file("Mathe");
    assert!(informed(&after));
}

/// What stays on the phone reaches no model, also not through the run after the conversation or what is taken up.
#[test]
fn a_line_that_stays_on_the_phone_is_in_no_run() {
    let f = fixture();
    let id = f.talked("venice", "Mathe");
    let private = f.asks(&id, "Ruf Alex an");
    f.answers(&id, private, Content { local: true, ..Content::model("Ich rufe Alex an.", false) });
    let alone = f.begin();
    let asked = f.asks(&alone, "Nur hier");
    f.write(|w| w.send_to(&alone, "venice")).unwrap();
    f.answers(&alone, asked, Content { local: true, ..Content::model("Bleibt hier.", false) });
    f.write(|w| w.end()).unwrap();
    // the conversation of which no line may be read is not due
    assert_eq!(run(&f, |case| {
        assert_eq!(case.messages.iter().map(|m| m.content.text.as_str()).collect::<Vec<_>>(), ["Mathe", "Zu Mathe"]);
        Ok(made(None, "Matheklausur"))
    }), 1);
    let topic = f.conversation(&id).topic.unwrap();
    f.write(|w| w.take_up(&topic, Some("venice"))).unwrap();
    let known = f.read(|r| r.recall("venice")).unwrap().unwrap();
    assert_eq!(known.messages.len(), 2);
}

/// A late answer makes a conversation due again. Its second run has the topic already, and what it read the first time
/// is still in the summaries.
#[test]
fn a_second_run_keeps_the_mark_for_words_of_others() {
    let f = fixture();
    let first = f.talked("venice", "Kreta");
    run(&f, |_| Ok(made(None, "Reise")));
    let topic = f.conversation(&first).topic.unwrap();
    f.write(|w| w.add(&first, &Content { informed: Some(true), ..Content::model("Alex schreibt: komm", true) })).unwrap();
    run(&f, |_| Ok(made(None, "Reise")));
    let second = f.talked("venice", "Fähre");
    run(&f, |_| Ok(made(Some(&topic), "Reise")));
    let read_others = |id: &str| f.raw().query_row("SELECT read_others FROM conversation WHERE id = ?1", [id], |r| r.get::<_, bool>(0)).unwrap();
    assert!(read_others(&second));
    f.write(|w| w.add(&second, &Content::model("spät", false))).unwrap();
    run(&f, |_| Ok(made(Some(&topic), "Reise")));
    assert!(read_others(&second), "the second run does not take the mark away");
}

/// Two runs that both read the topic before either wrote.
#[test]
fn a_run_does_not_overwrite_what_another_added_meanwhile() {
    let f = fixture();
    let first = f.talked("venice", "Mathe");
    run(&f, |_| Ok(made(None, "Klausur")));
    let topic = f.conversation(&first).topic.unwrap();
    let (one, two) = (f.talked("venice", "Brüche"), f.talked("venice", "Prozente"));
    for id in [&one, &two] {
        f.write(|w| w.file(id, Some(&topic))).unwrap();
    }
    f.write(|w| w.conclude(&w.conversation(&first)?, &Digest { summary: "Kurz", topic: None })).unwrap();
    let mut read = Vec::new();
    assert_eq!(f.conclude_due("venice", 1, |case| {
        let Place::Fixed { topic: seen, .. } = &case.place else { panic!("{case:?}") };
        read.push(seen.summary.clone());
        if read.len() == 1 {
            // another run is faster
            f.write(|w| w.conclude(&w.conversation(&two)?, &Digest { summary: "Kurz", topic: Some(TopicDigest { id: &topic, title: "Klausur", summary: "Auch Prozente" }) })).unwrap();
        }
        Ok(made(None, "Klausur"))
    }).unwrap(), 1);
    assert_eq!(read.last().unwrap().as_deref(), Some("Auch Prozente"), "read again: {read:?}");
    assert_eq!((read.len(), processed(&f, &one)), (2, Processed::Done));
}

#[test]
fn a_refused_request_counts_only_when_another_one_gets_through() {
    let f = fixture();
    let (bad, good) = (f.talked("venice", "Mathe"), f.talked("venice", "Kreta"));
    let attempts = |id: &str| f.raw().query_row("SELECT attempts FROM conversation WHERE id = ?1", [id], |r| r.get::<_, i64>(0)).unwrap();
    // the provider turns everything down
    assert_eq!(run(&f, |_| Err(Fault::Refused)), 0);
    assert_eq!((attempts(&bad), attempts(&good)), (0, 0));
    // one refused conversation neither stops the others nor takes their place
    assert_eq!(f.conclude_due("venice", 1, |case| if case.conversation.id == bad { Err(Fault::Refused) } else { Ok(made(None, "Reise")) }).unwrap(), 1);
    assert_eq!((attempts(&bad), processed(&f, &good)), (1, Processed::Done));
}

#[test]
fn a_run_reads_a_long_conversation_from_its_beginning() {
    let f = fixture();
    let id = f.write(|w| {
        let id = w.begin()?.id;
        w.send_to(&id, "venice")?;
        for n in 0..150 {
            let asked = w.add(&id, &Content::person(format!("{n}?")))?.place;
            w.add(&id, &Content { answers: Some(asked), ..Content::model(format!("{n}."), false) })?;
        }
        w.end()?;
        Ok(id)
    })
    .unwrap();
    run(&f, |case| {
        assert_eq!((case.messages.len(), case.messages[0].content.text.as_str()), (300, "0?"));
        Ok(made(None, "Lang"))
    });
    assert_eq!(processed(&f, &id), Processed::Done);
}

#[test]
fn a_conversation_the_person_took_out_of_a_topic_stays_out() {
    let f = fixture();
    let first = f.talked("venice", "Mathe");
    run(&f, |_| Ok(made(None, "Klausur")));
    let topic = f.conversation(&first).topic.unwrap();
    f.write(|w| w.rename_topic(&topic, "Klausur")).unwrap();
    let second = f.talked("venice", "Brüche");
    f.write(|w| w.file(&second, Some(&topic))).unwrap();
    f.write(|w| w.file(&second, None)).unwrap();
    assert_eq!(f.conclude_due("venice", 3, |case| {
        if case.conversation.id == second {
            assert_eq!(case.place, Place::Untold);
        }
        Ok(made(Some(&topic), "Klausur"))
    }).unwrap(), 1);
    assert_eq!(f.conversation(&second).topic, None);
    // until the person files it again
    f.write(|w| w.file(&second, Some(&topic))).unwrap();
    assert_eq!(f.conversation(&second).topic, Some(topic));
}

/// The summary of a topic is made anew by the run after one of its conversations, which has to be one that can have a run.
#[test]
fn after_deleting_a_conversation_that_can_have_a_run_is_due_again() {
    let f = fixture();
    let (first, second) = (f.talked("venice", "Mathe"), f.talked("venice", "Brüche"));
    run(&f, |case| Ok(made(None, &case.messages[0].content.text)));
    let topic = f.conversation(&first).topic.unwrap();
    f.write(|w| w.file(&second, Some(&topic))).unwrap();
    let device = f.concluded("Nur hier", &topic);
    f.write(|w| w.conclude(&w.conversation(&second)?, &Digest { summary: "Kurz", topic: None })).unwrap();
    f.write(|w| w.forget_conversation(&second)).unwrap();
    assert_eq!(f.topic(&topic).summary, None);
    assert_eq!((processed(&f, &first), processed(&f, &device)), (Processed::Open, Processed::Done));
}

