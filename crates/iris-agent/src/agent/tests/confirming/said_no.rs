//! The user says no, and the model takes it for a yes.

use super::*;

/// The model claims that `words` agree to `asks` and name it: the user is asked once more, and nothing is carried out.
fn asked_again(asks: (&'static str, Value), words: &str) {
    let (mut chat, q) = Chat::asked(asks);
    let again = chat.asks(words, vec![calls(&[named(&q)])]);
    assert_eq!((again.id, again.yes_text), (q.id, q.yes_text), "{words}");
    assert!(chat.ran().is_empty(), "{words}");
}

#[test]
fn a_no_never_sends_or_deletes() {
    for words in ["Nein, nicht an Max senden", "Stopp, schick das nicht an Max", "Sende das an Anna statt an Max", "Okay, dann sende das nicht an Max", "Sende das ja nicht an Max"] {
        asked_again(send("Max"), words);
    }
    for words in ["Nein, nicht löschen", "Lösch das bloß nicht", "Ja, lösch das erst morgen"] {
        asked_again(delete(), words);
    }
}

#[test]
fn a_no_counts_in_the_language_of_the_question_too() {
    let (mut chat, q) = Chat::asked(delete());
    chat.script.replies.lock().unwrap().push_back((200, calls(&[named(&q)])));
    let (m, actions) = (model(), every());
    let begun = chat.agent.desk.begin(NOW);
    let outcome = chat.agent.start(Request { begun, lang: "en", ..request("Lösch das bloß nicht", &m, &actions) }, &chat.host);
    assert!(matches!(outcome, Outcome::Confirm { .. }), "{outcome:?}");
    assert!(chat.ran().is_empty());
}

#[test]
fn a_no_agrees_to_no_service() {
    let mut chat = Chat::new();
    chat.host.consent = Some(("lyrics.show", "genius.com"));
    let q = chat.asks("Zeig mir den Liedtext", vec![calls(&[("lyrics_show", json!({"song": "Beispiellied"}))])]);
    chat.asks("Nein, lieber nicht", vec![calls(&[decide(&q, "yes")])]);
    assert!(chat.ran().is_empty());
}

/// What can be undone stays the model's to judge: "nicht schlecht" is a yes.
#[test]
fn where_it_can_be_undone_the_model_judges_the_sentence() {
    let (mut chat, q) = Chat::asked(event("16:00"));
    chat.answers("Nicht schlecht, mach das", vec![calls(&[decide(&q, "yes")]), text("Eingetragen.")]);
    assert_eq!(chat.ran(), ["calendar.event"]);
}

/// The user dismisses a question while Iris is about to ask another. Her answer to that comes last, so a bare yes no longer means the
/// question before it.
#[test]
fn after_the_answer_to_a_dismissed_question_a_plain_yes_means_no_other() {
    let (mut chat, first) = Chat::asked(delete());
    let closed = chat.agent.desk.close(&first.id).unwrap();
    let second = chat.asks("Trag den Zahnarzt ein", vec![calls(&[event("16:00")])]);
    chat.script.replies.lock().unwrap().push_back((200, text("Gut, ich lösche nichts. Sonst noch etwas?")));
    assert!(matches!(chat.agent.decline(closed, &chat.host), Outcome::Answer { .. }));
    assert_eq!(chat.open(), [Question { asked: false, ..second.clone() }]);
    let again = chat.asks("Ja", vec![calls(&[decide(&second, "yes")])]);
    assert_eq!(again.id, second.id);
    assert!(chat.ran().is_empty());
}
