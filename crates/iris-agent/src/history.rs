//! The earlier texts of the conversation: which of them go along with a request, and whether one of them may repeat
//! what Iris looked up.

use crate::budget::{bytes, HISTORY};
use crate::conversation;
use crate::cut;
use crate::provider::Message;
use serde::Deserialize;
use std::borrow::Cow;

/// Most earlier messages of the conversation that are sent along.
pub const MAX_HISTORY: usize = 12;
/// Stands at the end of a text that was cut.
const CUT: &str = " …";

/// One earlier message, as the host keeps it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Earlier {
    #[serde(flatten)]
    pub message: Message,
    /// For an answer: what [`crate::Agent::informed`] said about it. `None` counts as true: nobody knows what an answer
    /// of the phone, of another model or of an older app repeats.
    #[serde(default)]
    pub informed: Option<bool>,
    /// For an answer the user interrupted: the part of it they heard ([`crate::conversation::cut_off`]).
    #[serde(default)]
    pub heard: Option<String>,
    /// What [`crate::recall`] says about a topic that was taken up. It always goes along, ahead of the messages and
    /// besides [`MAX_HISTORY`] and [`HISTORY`]: it has a room of its own.
    #[serde(default)]
    pub note: bool,
}

impl Earlier {
    fn may_quote(&self) -> bool {
        matches!(self.message, Message::Assistant { .. }) && self.informed != Some(false)
    }
}

/// What goes to the model, oldest first, and whether one of these texts may quote others: a message that is not sent does
/// not count. The latest exchanges go along whole, each with its question and its answer, as long as they stay within
/// [`HISTORY`] and [`MAX_HISTORY`]. The very last one is always there: "shorter, please" means nothing without it. When it
/// alone is too large, its texts are cut.
pub(crate) fn sent(history: &[Earlier]) -> (Vec<Message>, bool) {
    let note = history.iter().find(|e| e.note && text_of(&e.message).is_some());
    let (mut messages, mut quotes) = exchanged(history);
    if let Some(note) = note {
        messages.insert(0, note.message.clone());
        quotes = quotes || note.may_quote();
    }
    (messages, quotes)
}

/// `history` with every interrupted answer cut off where the user stopped listening.
pub(crate) fn as_heard<'a>(history: &'a [Earlier], lang: &str) -> Cow<'a, [Earlier]> {
    if history.iter().all(|e| e.heard.is_none()) {
        return Cow::Borrowed(history);
    }
    let cut = |mut e: Earlier| {
        if let (Some(heard), Message::Assistant { content: Some(content), .. }) = (&e.heard, &mut e.message) {
            *content = conversation::cut_off(content, heard.trim().chars().count(), lang).into_owned();
        }
        e
    };
    Cow::Owned(history.iter().cloned().map(cut).collect())
}

/// [`sent`] without the note.
fn exchanged(history: &[Earlier]) -> (Vec<Message>, bool) {
    let texts: Vec<&Earlier> = history.iter().filter(|e| !e.note && text_of(&e.message).is_some()).collect();
    let (mut from, mut room) = (texts.len(), bytes(HISTORY));
    while from > 0 {
        let begin = texts[..from].iter().rposition(|e| matches!(e.message, Message::User { .. })).unwrap_or(0);
        let needs: usize = texts[begin..from].iter().map(|e| size(&e.message)).sum();
        if texts.len() - begin > MAX_HISTORY || needs > room {
            if from == texts.len() {
                let last = &texts[begin.max(from.saturating_sub(MAX_HISTORY))..];
                return (shortened(last, room), may_quote(last));
            }
            break;
        }
        room -= needs;
        from = begin;
    }
    (texts[from..].iter().map(|e| e.message.clone()).collect(), may_quote(&texts[from..]))
}

fn may_quote(texts: &[&Earlier]) -> bool {
    texts.iter().any(|e| e.may_quote())
}

/// The text of a message of the user or the assistant; `None` for everything a history does not hold.
fn text_of(message: &Message) -> Option<&str> {
    match message {
        Message::User { content } => Some(content),
        Message::Assistant { content, tool_calls } if tool_calls.is_empty() => content.as_deref(),
        _ => None,
    }
}

/// The bytes of `message` in a request. There a quotation mark or a line break takes two.
fn size(message: &Message) -> usize {
    cut::size(message)
}

/// `texts` in `room` bytes: the short ones whole, and the beginning of the others.
fn shortened(texts: &[&Earlier], mut room: usize) -> Vec<Message> {
    let mut order: Vec<usize> = (0..texts.len()).collect();
    order.sort_by_key(|at| size(&texts[*at].message));
    let mut out: Vec<Message> = texts.iter().map(|e| e.message.clone()).collect();
    for (done, at) in order.into_iter().enumerate() {
        let share = room / (texts.len() - done);
        if size(&out[at]) > share {
            shorten(&mut out[at], share);
        }
        room = room.saturating_sub(size(&out[at]));
    }
    out
}

fn shorten(message: &mut Message, room: usize) {
    // everything around the text, with its quotation marks
    let frame = 2 + size(message) - text_of(message).map_or(0, |text| cut::size(&text));
    let room = room.saturating_sub(frame + CUT.len());
    if let Message::User { content } | Message::Assistant { content: Some(content), .. } = message {
        *content = cut::split(content, room).map_or(String::new(), |(begin, _)| begin.to_string()) + CUT;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn earlier(v: serde_json::Value) -> Earlier {
        serde_json::from_value(v).unwrap()
    }

    fn quotes(history: &[Earlier]) -> bool {
        sent(history).1
    }

    #[test]
    fn an_answer_may_quote_others_unless_it_says_otherwise() {
        let answer = |informed: serde_json::Value| earlier(json!({"role": "assistant", "content": "Ja.", "informed": informed}));
        assert!(quotes(&[earlier(json!({"role": "assistant", "content": "Ja."}))]), "a missing field counts as true");
        assert!(quotes(&[answer(json!(null))]) && quotes(&[answer(json!(true))]));
        assert!(!quotes(&[answer(json!(false))]));
        assert!(quotes(&[answer(json!(true)), answer(json!(false))]), "one is enough");
        // the user's own words are the user's
        assert!(!quotes(&[earlier(json!({"role": "user", "content": "Hallo"}))]) && !quotes(&[]));
    }

    #[test]
    fn an_interrupted_answer_is_read_as_far_as_it_was_heard() {
        let history = [user("Was steht an?"), earlier(json!({"role": "assistant", "content": "Montag Sport. Dienstag Zahnarzt.", "heard": "Montag Sport."})), user("Nein, später")];
        let read = contents(&as_heard(&history, "de"));
        assert!(read[1].starts_with("Montag Sport. (") && !read[1].contains("Zahnarzt"), "{}", read[1]);
        assert_eq!((&read[0], &read[2]), (&"Was steht an?".to_string(), &"Nein, später".to_string()));
        // only Iris can be interrupted
        let users = [earlier(json!({"role": "user", "content": "Hallo du", "heard": "Hallo"}))];
        assert_eq!(contents(&as_heard(&users, "de")), ["Hallo du"]);
    }

    #[test]
    fn only_what_is_sent_counts() {
        let user = earlier(json!({"role": "user", "content": "Hallo"}));
        let informed = earlier(json!({"role": "assistant", "content": "Alex schreibt: …", "informed": true}));
        let after = |n: usize| [vec![informed.clone()], vec![user.clone(); n]].concat();
        assert_eq!(sent(&after(MAX_HISTORY - 1)).0.len(), MAX_HISTORY);
        assert!(quotes(&after(MAX_HISTORY - 1)), "the oldest that is sent");
        assert!(!quotes(&after(MAX_HISTORY)), "one more and it is not sent any more");
    }

    fn user(text: &str) -> Earlier {
        earlier(json!({"role": "user", "content": text}))
    }

    fn answer(text: &str) -> Earlier {
        earlier(json!({"role": "assistant", "content": text, "informed": false}))
    }

    fn contents(history: &[Earlier]) -> Vec<String> {
        sent(history).0.iter().map(|m| text_of(m).unwrap().to_string()).collect()
    }

    fn all(messages: &[Message]) -> usize {
        messages.iter().map(size).sum()
    }

    /// An exchange of exactly `len` bytes in the request.
    fn exchange(len: usize) -> [Earlier; 2] {
        let frame = size(&user("").message) + size(&answer("").message);
        [user("a"), answer(&"b".repeat(len - frame - 1))]
    }

    #[test]
    fn a_hundred_long_exchanges_stay_within_the_budget_and_the_latest_are_whole() {
        let long = |n: usize| [user(&format!("Frage {n}: {}", "Wie geht das? ".repeat(20))), answer(&format!("Antwort {n}: {}", "So „geht“ das.\n".repeat(150)))];
        let history: Vec<Earlier> = (0..100).flat_map(long).collect();
        let (messages, _) = sent(&history);
        assert!(all(&messages) <= bytes(HISTORY) && messages.len() >= 4 && messages.len() <= MAX_HISTORY, "{} in {} bytes", messages.len(), all(&messages));
        assert!(messages.len() % 2 == 0 && matches!(messages[0], Message::User { .. }), "a question and its answer go together");
        let last: Vec<Message> = history[history.len() - messages.len()..].iter().map(|e| e.message.clone()).collect();
        assert_eq!(messages, last);
        // short ones are limited by their number
        let short: Vec<Earlier> = (0..100).flat_map(|n| [user(&format!("{n}?")), answer("Ja.")]).collect();
        assert_eq!(contents(&short).len(), MAX_HISTORY);
    }

    #[test]
    fn exactly_the_budget_goes_along_and_a_byte_more_does_not() {
        let half = bytes(HISTORY) / 2;
        for (older, kept) in [(half, 4), (half + 1, 2)] {
            let history = [exchange(older), exchange(half)].concat();
            assert_eq!(sent(&history).0.len(), kept, "{older}");
        }
        // what a quotation mark takes in the request counts, not what it is
        let quotes = [user("a"), answer(&"\"".repeat(bytes(HISTORY) / 2 - 100))];
        assert_eq!(sent(&[exchange(400), quotes].concat()).0.len(), 2);
    }

    #[test]
    fn an_exchange_never_loses_its_question() {
        // twelve would begin with an answer whose question is gone
        let history: Vec<Earlier> = [vec![user("Alt?"), answer("Ja."), answer("Und noch etwas.")], (0..5).flat_map(|n| [user(&format!("{n}?")), answer("Ja.")]).collect(), vec![user("Neu?")]].concat();
        let sent = contents(&history);
        assert_eq!((sent.len(), sent[0].as_str()), (11, "0?"));
        // the app may have dropped the question itself, and a question may have no answer
        assert_eq!(contents(&[answer("Ja."), user("a"), user("b"), answer("c")]), ["Ja.", "a", "b", "c"]);
    }

    #[test]
    fn the_last_exchange_goes_along_even_when_it_is_too_large() {
        let text = "Übung macht \"den\" Meister. ".repeat(2_000);
        let history = [user("Alt?"), answer("Ja."), user("Schreib mir einen langen Text"), answer(&text)];
        let (messages, _) = sent(&history);
        assert!(all(&messages) <= bytes(HISTORY) && all(&messages) > bytes(HISTORY) - 100, "{}", all(&messages));
        let texts = contents(&history);
        assert_eq!((texts.len(), texts[0].as_str()), (2, "Schreib mir einen langen Text"), "the short one stays whole");
        let begin = texts[1].strip_suffix(CUT).expect("it says that it was cut");
        assert!(text.starts_with(begin) && text[begin.len()..].starts_with(' '), "after a word: {}", &begin[begin.len() - 20..]);
        // both too long: they share the room
        let texts = contents(&[user(&text), answer(&text)]);
        assert!(texts.iter().all(|t| t.len() > bytes(HISTORY) / 3 && t.ends_with(CUT)));
        // without a space to end at, the room is used up to the last byte and not beyond
        let solid = "a".repeat(40_000);
        assert_eq!(all(&sent(&[user(&solid), answer(&solid)]).0), bytes(HISTORY));
        // one question with more answers than can go along
        let many: Vec<Earlier> = std::iter::once(user("a")).chain((0..20).map(|n| answer(&n.to_string()))).collect();
        assert_eq!((contents(&many).len(), contents(&many)[11].as_str()), (MAX_HISTORY, "19"));
        assert_eq!(contents(&[]), Vec::<String>::new());
    }

    #[test]
    fn an_answer_that_has_no_room_any_more_does_not_count_as_quoting() {
        let informed = earlier(json!({"role": "assistant", "content": "Alex schreibt: …", "informed": true}));
        let large = exchange(bytes(HISTORY) - 10).to_vec();
        assert!(!quotes(&[vec![user("Post?"), informed.clone()], large].concat()));
        assert!(quotes(&[user("Post?"), informed]));
    }

    #[test]
    fn the_note_about_a_topic_goes_along_however_long_the_conversation_is() {
        let note = Earlier { note: true, ..earlier(json!({"role": "assistant", "content": "Thema: Kreta", "informed": true})) };
        let exchange = |n: usize| [json!({"role": "user", "content": format!("{n}?")}), json!({"role": "assistant", "content": format!("{n}."), "informed": false})].map(earlier);
        for exchanges in [0, 3, 6, 20] {
            let history: Vec<Earlier> = std::iter::once(note.clone()).chain((0..exchanges).flat_map(exchange)).collect();
            let (messages, quotes) = sent(&history);
            assert_eq!(messages.len(), 1 + (2 * exchanges).min(MAX_HISTORY), "{exchanges}");
            assert_eq!((&messages[0], quotes), (&note.message, true), "{exchanges}");
        }
    }
}
