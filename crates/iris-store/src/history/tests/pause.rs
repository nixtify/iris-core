//! When what is said belongs to the conversation that goes on, and when it begins a new one.

use super::*;

const MINUTE: i64 = 60_000;

/// What the caller does with every sentence. Says which conversation it went to.
fn talk(history: &History, receiver: Option<&str>) -> String {
    let said = history.write(|w| {
        let id = w.go_on(receiver)?.id;
        w.add(&id, &Content::person("Hallo"))?;
        if let Some(receiver) = receiver {
            w.send_to(&id, receiver)?;
        }
        Ok(id)
    });
    said.unwrap()
}

#[test]
fn a_pause_of_more_than_half_an_hour_begins_a_new_conversation() {
    let f = fixture();
    let first = talk(&f, None);
    f.pass(10 * MINUTE);
    assert_eq!(talk(&f, None), first);
    // counted from the last message, not from the beginning
    f.pass(30 * MINUTE);
    assert_eq!(talk(&f, None), first);
    f.pass(30 * MINUTE + 1);
    let second = talk(&f, None);
    assert_ne!(second, first);
    assert_eq!(f.conversation(&first).ended_at, Some(START + 40 * MINUTE));
    assert_eq!(f.read(|r| r.running()).unwrap().unwrap().id, second);
    f.pass(31 * MINUTE);
    assert_ne!(talk(&f, None), second);
    assert_eq!(f.read(|r| r.conversations(None)).unwrap().len(), 3);
}

/// The app was closed in between: what counts is in the file.
#[test]
fn a_conversation_goes_on_after_a_restart() {
    let Fixture { history, now, dir } = fixture();
    let first = talk(&history, Some("venice"));
    drop(history);
    now.fetch_add(10 * MINUTE, Ordering::Relaxed);
    let history = open(&dir, &now);
    assert_eq!(talk(&history, Some("venice")), first);
    drop(history);
    now.fetch_add(31 * MINUTE, Ordering::Relaxed);
    assert_ne!(talk(&open(&dir, &now), Some("venice")), first);
}

#[test]
fn an_answer_counts_as_well() {
    let f = fixture();
    let id = talk(&f, None);
    f.pass(29 * MINUTE);
    f.write(|w| w.add(&id, &Content::model("Fertig.", false))).unwrap();
    f.pass(29 * MINUTE);
    assert_eq!(talk(&f, None), id);
}

#[test]
fn another_provider_begins_a_new_conversation() {
    let f = fixture();
    // nothing was sent yet, so whoever comes first may read it
    let first = talk(&f, None);
    assert_eq!(talk(&f, Some("venice")), first);
    assert_eq!(talk(&f, Some("venice")), first);
    // what stays on the device tells nobody anything
    assert_eq!(talk(&f, None), first);
    let second = talk(&f, Some("openrouter"));
    assert_ne!(second, first);
    assert_eq!((f.conversation(&first).receiver.as_deref(), f.conversation(&second).receiver.as_deref()), (Some("venice"), Some("openrouter")));
    // going back does not reopen the old one
    assert!(![&first, &second].contains(&&talk(&f, Some("venice"))));
}

/// It only looks: the answer may still come from the phone.
#[test]
fn asking_does_not_note_the_receiver() {
    let f = fixture();
    let id = f.write(|w| w.go_on(Some("venice"))).unwrap().id;
    assert_eq!(f.conversation(&id).receiver, None);
    assert_eq!(f.write(|w| w.go_on(Some("openrouter"))).unwrap().id, id);
}

#[test]
fn an_empty_conversation_is_as_old_as_its_beginning() {
    let f = fixture();
    let first = f.begin();
    f.pass(30 * MINUTE);
    assert_eq!(f.write(|w| w.go_on(None)).unwrap().id, first);
    f.pass(1);
    assert_ne!(f.write(|w| w.go_on(None)).unwrap().id, first);
    missing(f.read(|r| r.conversation(&first)), Table::Conversation);
}

#[test]
fn a_clock_that_was_ahead_does_not_keep_a_conversation_going() {
    let f = fixture();
    f.pass(365 * 24 * 60 * MINUTE);
    let first = talk(&f, None);
    // set right by a little: nothing the person would notice
    f.pass(-MINUTE);
    assert_eq!(talk(&f, None), first);
    f.pass(-364 * 24 * 60 * MINUTE);
    assert_ne!(talk(&f, None), first);
}
