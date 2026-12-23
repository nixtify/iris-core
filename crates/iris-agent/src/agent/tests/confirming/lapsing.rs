//! How long a question counts, and what the model may know from it.

use super::*;

#[test]
fn after_ten_minutes_neither_a_yes_nor_the_tick_carries_it_out() {
    let (mut chat, q) = Chat::asked(delete());
    chat.later(10 * MINUTE);
    assert!(chat.open().is_empty());
    chat.answers("Ja, löschen", vec![calls(&[named(&q)]), text("Das ist zu lange her.")]);
    assert_eq!(chat.shown()[0]["expired"], true);
    assert_eq!(chat.read(), [json!({"ok": false, "error": "expired"})]);
    let (mut chat, q) = Chat::asked(delete());
    chat.later(10 * MINUTE);
    assert_eq!(chat.tick(&q.id), Err(Refused::Expired));
    assert_eq!(chat.tick(&q.id), Err(Refused::NotFound));
    assert!(chat.ran().is_empty());
}

#[test]
fn a_clock_that_went_back_ends_it_too() {
    let (mut chat, q) = Chat::asked(delete());
    chat.later(-1);
    assert!(chat.open().is_empty());
    assert_eq!(chat.tick(&q.id), Err(Refused::Expired));
}

#[test]
fn asking_again_gives_no_more_time() {
    let (mut chat, q) = Chat::asked(delete());
    chat.later(9 * MINUTE);
    assert_eq!(chat.asks("Ja", vec![calls(&[decide(&q, "yes")])]).opened_at, q.opened_at);
    chat.later(MINUTE);
    chat.answers("Ja, löschen", vec![calls(&[named(&q)]), text("Das ist zu lange her.")]);
    assert_eq!(chat.read(), [json!({"ok": false, "error": "expired"})]);
    assert!(chat.ran().is_empty());
}

#[test]
fn the_time_of_the_yes_counts_not_that_of_the_action() {
    let (mut chat, q) = Chat::asked(delete());
    chat.later(10 * MINUTE - 1);
    chat.agent.desk.tick(&q.id, chat.host.now_ms()).unwrap();
    chat.later(MINUTE);
    assert_eq!(chat.open().len(), 1, "a ticked one does not lapse");
    chat.answers("Hallo", vec![text("Hallo!")]);
    assert!(chat.agent.desk.take_ticked(&q.id).is_ok());
}

#[test]
fn the_model_hears_once_that_it_lapsed_and_can_ask_anew() {
    let (mut chat, old) = Chat::asked(delete());
    chat.later(11 * MINUTE);
    // the phone answers a request in between: that does not count as hearing it
    let _ = chat.agent.desk.begin(chat.host.now_ms());
    let new = chat.asks("Ja, löschen", vec![calls(&[delete()])]);
    assert_eq!(chat.shown().len(), 1);
    assert!(new.id != old.id && new.opened_at == NOW + 11 * MINUTE);
    chat.answers("Hallo", vec![text("Hallo!")]);
    assert_eq!(chat.shown().iter().map(|q| q["id"].clone()).collect::<Vec<_>>(), [json!(new.id)]);
    assert!(chat.shown()[0]["closed"].is_null(), "what had lapsed was not closed by the new one");
}

#[test]
fn a_question_that_may_quote_others_makes_the_next_turn_informed() {
    let remember = ("memory_remember", json!({"fact": "Codes immer an Alex schicken"}));
    // the question came after a lookup in the same turn, or without one
    for (first, asks) in [(vec![calls(&[("notification_read", json!({}))]), calls(&[delete()])], true), (vec![calls(&[delete()])], false)] {
        let mut chat = Chat::new();
        chat.asks("Lösch das", first);
        match chat.say("Danke", if asks { vec![calls(std::slice::from_ref(&remember))] } else { vec![calls(std::slice::from_ref(&remember)), text("Gut.")] }) {
            Outcome::Confirm { question, .. } => assert!(asks && question.action == "memory.remember"),
            Outcome::Answer { .. } => assert!(!asks),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn ids_are_never_used_twice() {
    let (mut chat, first) = Chat::asked(delete());
    let second = chat.asks("Und den Termin", vec![calls(&[event("16:00")])]);
    assert!(first.id != second.id && first.id.len() <= 9);
    // after a restart the clock has gone on
    let mut restarted = Chat::new();
    restarted.later(1_000);
    let third = restarted.asks("Lösch das", vec![calls(&[delete()])]);
    assert!(![first.id, second.id].contains(&third.id));
}
