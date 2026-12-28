//! What was said, as it is kept, turned into what a model may read. Of an answer the phone gave without a model it gets to
//! know the action and never the text: that may be a list, an appointment or somebody's message.

use crate::history::Earlier;
use crate::provider::Message;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

const DE: &str = include_str!("../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../lang/agent/en.toml");

/// `[history]` of `lang/agent/<code>.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    /// In place of an answer of the phone, with the action it comes from.
    hidden_action: String,
    /// The same when it comes from no action.
    hidden: String,
}

fn words(lang: &str) -> &'static Words {
    #[derive(Deserialize)]
    struct File {
        history: Words,
    }
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| [("de", DE), ("en", EN)].map(|(code, source)| (code, toml::from_str::<File>(source).expect("[history] of lang/agent is valid").history)).into());
    all.get(lang).unwrap_or_else(|| &all["en"])
}

/// One message of a conversation that was kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said<'a> {
    Person(&'a str),
    /// An answer or a question of a model. `informed`: whether it may repeat words of others; `None` counts as true.
    Model { text: &'a str, informed: Option<bool> },
    /// An answer the phone gave, and the action it comes from.
    Phone { action: Option<&'a str> },
}

impl Said<'_> {
    /// Nothing in it, like an answer that failed before its first word.
    pub(crate) fn is_empty(&self) -> bool {
        matches!(self, Said::Person(text) | Said::Model { text, .. } if text.trim().is_empty())
    }
}

/// `said` as the model reads it, in the same order. Takes any part of a conversation, such as its last messages.
pub fn earlier<'a>(said: impl IntoIterator<Item = Said<'a>>, lang: &str) -> Vec<Earlier> {
    let answer = |content: String, informed| Earlier { message: Message::Assistant { content: Some(content), tool_calls: Vec::new() }, informed, heard: None, note: false };
    let read = said.into_iter().filter(|s| !s.is_empty()).map(|said| match said {
        Said::Person(text) => Earlier { message: Message::User { content: text.into() }, informed: None, heard: None, note: false },
        Said::Model { text, informed } => answer(text.into(), informed),
        // these are our own words, and they repeat nobody
        Said::Phone { action: Some(action) } => answer(words(lang).hidden_action.replace("{action}", action), Some(false)),
        Said::Phone { action: None } => answer(words(lang).hidden.clone(), Some(false)),
    });
    read.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_model_reads_which_action_the_phone_answered_with_and_not_what() {
        let said = [
            Said::Person("Was steht an?"),
            Said::Phone { action: Some("calendar.show") },
            Said::Phone { action: None },
            Said::Model { text: "Alex kommt.", informed: Some(true) },
            Said::Model { text: " ", informed: None },
        ];
        let read = earlier(said, "de");
        assert_eq!(read.iter().map(|e| e.informed).collect::<Vec<_>>(), [None, Some(false), Some(false), Some(true)]);
        let sent: Vec<_> = read.iter().map(|e| serde_json::to_value(&e.message).unwrap()).collect();
        assert_eq!(sent[0], json!({"role": "user", "content": "Was steht an?"}));
        assert!(sent[1]["content"].as_str().unwrap().contains("calendar.show"));
        assert_eq!(sent[3], json!({"role": "assistant", "content": "Alex kommt."}));
        for lang in ["de", "en"] {
            let w = words(lang);
            assert!(w.hidden_action.contains("{action}") && !w.hidden.contains('{'), "{lang}");
        }
    }
}
