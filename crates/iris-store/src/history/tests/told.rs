//! What a model may read of a conversation.

use super::*;

impl Fixture {
    /// The person says something; the place of it.
    pub(super) fn asks(&self, conversation: &str, text: &str) -> i64 {
        self.say(conversation, text).place
    }

    pub(super) fn answers(&self, conversation: &str, to: i64, content: Content) -> Message {
        self.write(|w| w.add(conversation, &Content { answers: Some(to), ..content })).unwrap()
    }

    fn told(&self, conversation: &str) -> Vec<String> {
        let read = self.read(|r| r.told(conversation, i64::MAX, 99)).unwrap();
        read.into_iter().map(|m| m.content.text).collect()
    }
}

#[test]
fn only_what_was_answered_is_read() {
    let f = fixture();
    let id = f.begin();
    let asked = f.asks(&id, "Wie ist das Wetter?");
    assert!(f.told(&id).is_empty(), "nobody knows yet whether it stays on the phone");
    f.answers(&id, asked, Content::model("Sonnig.", false));
    let failed = f.asks(&id, "Und morgen?");
    f.answers(&id, failed, Content { state: Completion::Failed, ..Content::model("Ich erreiche niemanden.", false) });
    f.asks(&id, "Hallo?");
    assert_eq!(f.told(&id), ["Wie ist das Wetter?", "Sonnig."]);
}

#[test]
fn a_line_that_stays_on_the_phone_is_read_by_nobody() {
    let f = fixture();
    let id = f.begin();
    let private = f.asks(&id, "Ruf Alex an");
    f.answers(&id, private, Content::phone("Ich rufe Alex an.", "call.start"));
    // the question before the yes, and the answer after it: one that stays is enough
    f.answers(&id, private, Content { local: true, ..Content::phone("Erledigt.", "call.start") });
    let public = f.asks(&id, "Mach das Licht an");
    f.answers(&id, public, Content::phone("An.", "flashlight.set"));
    assert_eq!(f.told(&id), ["Mach das Licht an", "An."]);
}

/// Two windows write into the same conversation: each answer goes with what it answers, whatever lies between.
#[test]
fn an_answer_goes_with_its_question_and_not_with_the_one_before_it() {
    let f = fixture();
    let id = f.begin();
    let private = f.asks(&id, "Was schreibt Alex?");
    let public = f.asks(&id, "Wie spät ist es?");
    f.answers(&id, public, Content::model("Acht.", false));
    f.answers(&id, private, Content { local: true, ..Content::phone("Alex schreibt …", "notification.reply") });
    assert_eq!(f.told(&id), ["Wie spät ist es?", "Acht."]);
    let later = f.asks(&id, "Und in Ruhe?");
    let other = f.asks(&id, "Danke");
    f.answers(&id, other, Content::model("Gern.", false));
    f.answers(&id, later, Content::model("Kurz nach acht.", false));
    assert_eq!(f.told(&id), ["Wie spät ist es?", "Acht.", "Und in Ruhe?", "Kurz nach acht.", "Danke", "Gern."]);
}

#[test]
fn the_last_ones_before_a_place_of_one_conversation() {
    let f = fixture();
    let other = f.begin();
    let asked = f.asks(&other, "Woanders");
    f.answers(&other, asked, Content::model("Ja.", false));
    let id = f.begin();
    for n in 0..3 {
        let asked = f.asks(&id, &format!("Frage {n}"));
        f.answers(&id, asked, Content::model(format!("Antwort {n}"), false));
    }
    let now = f.asks(&id, "Jetzt");
    let read = f.read(|r| r.told(&id, now, 3)).unwrap();
    assert_eq!(read.iter().map(|m| m.content.text.as_str()).collect::<Vec<_>>(), ["Antwort 1", "Frage 2", "Antwort 2"]);
}

#[test]
fn an_answer_answers_a_question_of_its_conversation() {
    let f = fixture();
    let old = f.begin();
    let elsewhere = f.asks(&old, "Hallo");
    let id = f.begin();
    let asked = f.asks(&id, "Hallo");
    let answer = f.answers(&id, asked, Content { marks: vec!["untis".into()], ..Content::model("Hallo!", false) });
    assert_eq!((answer.content.answers, answer.content.marks), (Some(asked), vec!["untis".to_string()]));
    for wrong in [elsewhere, answer.place, asked + 99] {
        invalid(f.write(|w| w.add(&id, &Content { answers: Some(wrong), ..Content::model("Nein.", false) })), "message_answers");
    }
    assert_sound(&f.raw());
}
