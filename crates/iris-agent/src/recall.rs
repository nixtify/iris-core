//! What the model reads when a topic is taken up again: what was summed up about it, and how the last conversation ended.

use crate::history::Earlier;
use crate::provider::Message;
use crate::shorten::shorten;
use crate::stored::{earlier, Said};
use crate::tokens::estimate;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The summaries and the last messages together, in estimated tokens.
pub const RECALLED: usize = 4_000;
/// One summary.
const SUMMARY: usize = 1_000;
/// One message.
const MESSAGE: usize = 1_000;

const DE: &str = include_str!("../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../lang/agent/en.toml");

/// `[recall]` of `lang/agent/<code>.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    /// Says that a summary follows and nobody's own words.
    note: String,
    title: String,
    topic: String,
    last: String,
}

fn words(lang: &str) -> &'static Words {
    #[derive(Deserialize)]
    struct File {
        recall: Words,
    }
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| [("de", DE), ("en", EN)].map(|(code, source)| (code, toml::from_str::<File>(source).expect("[recall] of lang/agent is valid").recall)).into());
    all.get(lang).unwrap_or_else(|| &all["en"])
}

/// What is known about the topic.
#[derive(Clone, Copy, Debug)]
pub struct Recalled<'a> {
    pub title: Option<&'a str>,
    pub summary: Option<&'a str>,
    /// The summary of its last conversation.
    pub last: Option<&'a str>,
    /// The last messages of that conversation, oldest first.
    pub said: &'a [Said<'a>],
    /// Whether one of the summaries may repeat words of others.
    pub informed: bool,
}

/// The messages that go before those of the conversation that goes on, at most [`RECALLED`] together: first the summaries,
/// said to be some, then as many of the last messages as fit, the latest ones. An answer with a summary counts as one that
/// may quote others when `informed` says so, so that whatever comes from it is asked about like the answer itself.
pub fn recalled(topic: &Recalled, lang: &str) -> Vec<Earlier> {
    let words = words(lang);
    let mut note = words.note.clone();
    let parts = [(&words.title, topic.title, SUMMARY), (&words.topic, topic.summary, SUMMARY), (&words.last, topic.last, SUMMARY)];
    for (word, text, most) in parts {
        if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
            note = format!("{note}\n{word} {}", shorten(text, most));
        }
    }
    let mut room = RECALLED.saturating_sub(estimate(&note));
    let short = |text: &str| shorten(text, MESSAGE);
    let mut said: Vec<Earlier> = earlier(topic.said.iter().copied(), lang).into_iter().rev().map_while(|mut message| {
        let size = match &mut message.message {
            Message::User { content } | Message::Assistant { content: Some(content), .. } => {
                *content = short(content);
                estimate(content)
            }
            _ => 0,
        };
        room = room.checked_sub(size)?;
        Some(message)
    }).collect();
    // no summary is a text of the user: they never said it like that
    said.push(Earlier { message: Message::Assistant { content: Some(note), tool_calls: Vec::new() }, informed: Some(topic.informed), heard: None, note: true });
    said.reverse();
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(messages: &[Earlier]) -> Vec<String> {
        let text = |m: &Earlier| match &m.message {
            Message::User { content } | Message::Assistant { content: Some(content), .. } => content.clone(),
            other => panic!("{other:?}"),
        };
        messages.iter().map(text).collect()
    }

    #[test]
    fn the_summaries_come_first_and_say_what_they_are() {
        let said = [Said::Person("Prozente?"), Said::Model { text: "Von hundert.", informed: Some(false) }, Said::Phone { action: Some("timer.set") }];
        for (lang, informed) in [("de", true), ("en", false)] {
            let topic = Recalled { title: Some("Matheklausur"), summary: Some("Übt Brüche."), last: Some("Prozente erklärt."), said: &said, informed };
            let read = recalled(&topic, lang);
            assert_eq!(read.iter().map(|e| e.informed).collect::<Vec<_>>(), [Some(informed), None, Some(false), Some(false)]);
            let texts = texts(&read);
            assert!(texts[0].starts_with(&words(lang).note));
            for part in ["Matheklausur", "Übt Brüche.", "Prozente erklärt."] {
                assert!(texts[0].contains(part), "{}", texts[0]);
            }
            assert_eq!(&texts[1..3], ["Prozente?", "Von hundert."]);
        }
        // a topic of which nothing but the title is known
        let bare = Recalled { title: Some("Kreta"), summary: None, last: None, said: &[], informed: false };
        assert_eq!(texts(&recalled(&bare, "de")), [format!("{}\n{} Kreta", words("de").note, words("de").title)]);
    }

    #[test]
    fn everything_together_stays_in_its_room() {
        let long = "Wort ".repeat(4_000);
        let texts_of: Vec<String> = (0..40).map(|n| format!("{n} {}", "ä".repeat(n * 20))).collect();
        let many: Vec<Said> = texts_of.iter().map(|t| Said::Person(t)).collect();
        let huge = [Said::Person("weg"), Said::Person(&long), Said::Person(&long), Said::Person("zuletzt")];
        for (said, last) in [(many.as_slice(), texts_of[39].as_str()), (&huge, "zuletzt")] {
            for summary in [None, Some(long.as_str())] {
                let topic = Recalled { title: Some("T"), summary, last: summary, said, informed: false };
                let read = texts(&recalled(&topic, "de"));
                let size: usize = read.iter().map(|t| estimate(t)).sum();
                assert!(size <= RECALLED, "{size}");
                assert!(size > RECALLED / 2 && read.len() > 1, "{size} in {}", read.len());
                assert_eq!(read.last().unwrap(), last, "the latest is never the one that is missing");
            }
        }
    }
}
