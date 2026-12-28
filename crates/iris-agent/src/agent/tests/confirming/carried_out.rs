//! What is carried out besides the action itself: the calls behind it, the tick, the consent to a service.

use super::*;

fn timer() -> (&'static str, Value) {
    ("timer_set", json!({"seconds": 600}))
}

fn behind_it() -> (Chat, Question) {
    let mut chat = Chat::new();
    let q = chat.asks("Lösch die Erinnerung an den Müll und stell einen Timer", vec![calls(&[delete(), timer()])]);
    (chat, q)
}

#[test]
fn after_a_new_message_the_calls_behind_it_do_not_run_by_themselves() {
    let not_run = json!([{"tool": "timer_set", "arguments": {"seconds": 600}}]);
    for (decision, ran) in [(named as fn(&Question) -> _, vec!["reminder.delete"]), (|q| decide(q, "no"), vec![])] {
        let (mut chat, q) = behind_it();
        // asked again in between: they are not forgotten
        chat.asks("Ja", vec![calls(&[decide(&q, "yes")])]);
        chat.answers("Ja, löschen", vec![calls(&[decision(&q)]), text("Den Timer auch noch?")]);
        assert_eq!(chat.read()[0]["not_run"], not_run);
        assert_eq!(chat.ran(), ran);
    }
    // the tick after something else: the turn that asked answers, and its other calls are over
    let (mut chat, q) = behind_it();
    chat.weather();
    assert!(matches!(chat.tick(&q.id), Ok(Outcome::Answer { .. })));
    assert_eq!(chat.ran(), ["reminder.delete"]);
    assert_eq!(chat.read()[1], json!({"ok": false, "error": "not_run"}));
}

#[test]
fn a_tick_at_once_goes_on_with_the_calls_behind_it() {
    let (mut chat, q) = behind_it();
    chat.tick(&q.id).unwrap();
    assert_eq!(chat.ran(), ["reminder.delete", "timer.set"]);
}

#[test]
fn the_tick_needs_no_words_and_works_whether_it_was_asked_or_not() {
    for (asks, between) in [(send("Max"), false), (send("Max"), true), (delete(), true)] {
        let (mut chat, q) = Chat::asked(asks);
        if between {
            chat.weather();
        }
        assert!(matches!(chat.tick(&q.id), Ok(Outcome::Answer { .. })));
        assert_eq!(chat.ran(), [q.action]);
        assert_eq!(chat.host.ran.lock().unwrap()[0].0.args, q.args);
        assert_eq!(chat.read()[0], json!({"ok": true, "text": "ja, löschen"}), "the result of the call that asked");
    }
}

#[test]
fn a_tick_after_it_was_asked_again_answers_the_decision() {
    let (mut chat, q) = Chat::asked(delete());
    chat.asks("Ja, und wie spät ist es?", vec![calls(&[decide(&q, "yes"), ("clock_time", json!({}))])]);
    chat.tick(&q.id).unwrap();
    assert_eq!(chat.ran(), ["reminder.delete", "clock.time"]);
    assert_eq!(chat.read()[0], json!({"ok": true, "action": "reminder.delete", "result": {"ok": true, "text": "ja, löschen"}}));
}

#[test]
fn a_ticked_one_is_not_decided_again() {
    for decision in [named as fn(&Question) -> _, |q| decide(q, "no")] {
        let (mut chat, q) = Chat::asked(delete());
        // the tick comes while the model is thinking about the sentence
        chat.agent.desk.tick(&q.id, NOW).unwrap();
        chat.answers("Ja, löschen", vec![calls(&[decision(&q)]), text("Mache ich.")]);
        assert_eq!(chat.read(), [json!({"ok": false, "error": "already_confirmed"})]);
        assert!(chat.ran().is_empty() && chat.open()[0].confirmed);
        assert_eq!(chat.agent.desk.tick(&q.id, NOW), Err(Refused::NotFound), "a second tick does nothing");
        assert_eq!(chat.agent.desk.close(&q.id).err(), Some(Refused::AlreadyConfirmed));
        assert!(chat.carry_out(&q.id).is_ok());
        assert_eq!(chat.ran(), ["reminder.delete"]);
        assert_eq!(chat.carry_out(&q.id), Err(Refused::NotFound));
    }
}

#[test]
fn a_ticked_one_stays_when_a_new_action_asks_and_running_it_ends_that_question() {
    let (mut chat, first) = Chat::asked(delete());
    chat.agent.desk.tick(&first.id, NOW).unwrap();
    let second = chat.asks("Trag den Zahnarzt ein", vec![calls(&[event("16:00")])]);
    assert_eq!(chat.open().len(), 2);
    assert!(chat.carry_out(&first.id).is_ok());
    assert_eq!(chat.open(), [Question { asked: false, ..second }], "Iris has said something else since");
}

#[test]
fn a_question_that_was_dismissed_meanwhile_is_not_asked_again() {
    let (chat, q) = Chat::asked(delete());
    let desk = &chat.agent.desk;
    let desk::Closed(open) = desk.close(&q.id).unwrap();
    let Paused { session, call, .. } = open.paused.unwrap();
    let Err((_, _, refused)) = desk.ask_again(&q.id, true, session, call) else { panic!("it was gone") };
    assert_eq!(refused, Refused::NotFound);
}

fn lyrics() -> (&'static str, Value) {
    ("lyrics_show", json!({"song": "Beispiellied"}))
}

fn asks_for_lyrics() -> (Chat, Question) {
    let mut chat = Chat::new();
    chat.host.consent = Some(("lyrics.show", "genius.com"));
    let q = chat.asks("Zeig mir den Liedtext", vec![calls(&[lyrics()])]);
    assert_eq!((q.consent.as_deref(), q.risk), (Some("genius.com"), Risk::Read));
    (chat, q)
}

fn agreed_to(chat: &Chat) -> Vec<Option<String>> {
    chat.host.ran.lock().unwrap().iter().map(|(_, consent)| consent.clone()).collect()
}

#[test]
fn the_yes_to_a_service_reaches_the_action_from_a_sentence_and_from_the_tick() {
    let (mut chat, q) = asks_for_lyrics();
    chat.answers("Ja, mach", vec![calls(&[decide(&q, "yes")]), text("Hier.")]);
    assert_eq!(agreed_to(&chat), [Some("genius.com".to_string())]);
    let (mut chat, q) = asks_for_lyrics();
    chat.weather();
    chat.tick(&q.id).unwrap();
    assert_eq!(agreed_to(&chat), [Some("genius.com".to_string())]);
}

#[test]
fn a_service_is_agreed_to_only_when_that_was_asked_last() {
    let (mut chat, q) = asks_for_lyrics();
    chat.weather();
    chat.asks("Ja, such den Liedtext", vec![calls(&[named(&q)])]);
    assert!(agreed_to(&chat).is_empty());
    chat.answers("Nein", vec![calls(&[decide(&q, "no")]), text("Gut.")]);
    assert!(agreed_to(&chat).is_empty());
    // without a question nobody has agreed to anything
    chat.host.consent = None;
    chat.answers("Zeig mir den Liedtext", vec![calls(&[lyrics()]), text("Hier.")]);
    assert_eq!(agreed_to(&chat), [None]);
}
