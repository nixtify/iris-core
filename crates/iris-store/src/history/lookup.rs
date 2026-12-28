//! Looking topics up: those a provider may know, those that fit some words, and the conversations without one.

use super::read::{TOPIC, CONVERSATION};
use super::{read, Conversation, Reader, Result, Topic, MAX_TITLE};
use crate::text::{fold_search, repair_name};
use rusqlite::OptionalExtension;

/// The conversations of a topic that some provider has read.
const TOLD: &str = "SELECT 1 FROM conversation WHERE topic_id = topic.id AND receiver";

/// A shorter word only counts where a word begins: "am" is somewhere in nearly every text.
const SHORT: usize = 3;

impl Reader<'_> {
    /// The providers with which a topic was talked about, in the order they came. Whoever takes it up with another one gives
    /// that one what was said with these.
    pub fn receivers(&self, topic: &str) -> Result<Vec<String>> {
        self.topic(topic)?;
        let sql = "SELECT receiver FROM conversation WHERE topic_id = ?1 AND receiver IS NOT NULL GROUP BY receiver ORDER BY min(started_at), min(rowid)";
        let mut stmt = self.conn.prepare_cached(sql)?;
        let rows = stmt.query_map([topic], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether a provider may be told of a topic without asking the person: it was talked about with this one, and with no
    /// other.
    pub fn may_know(&self, topic: &str, receiver: &str) -> Result<bool> {
        Ok(self.receivers(topic)? == [receiver])
    }

    /// The topics `receiver` may know, the last one talked about first.
    pub fn known_to(&self, receiver: &str) -> Result<Vec<Topic>> {
        let sql = format!("{TOPIC} WHERE EXISTS ({TOLD} = ?1) AND NOT EXISTS ({TOLD} <> ?1) ORDER BY last_active_at DESC, rowid DESC");
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let rows = stmt.query_map([receiver], read::topic)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// At most `count` of the topics `receiver` may know whose title or summary has one of the words of `query`. The more
    /// words, the further up, and a word in the title counts twice. Without a word: the last ones talked about.
    pub fn find_topics(&self, query: &str, receiver: &str, count: usize) -> Result<Vec<Topic>> {
        let query = fold_search(query);
        let words: Vec<&str> = query.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        let hits = |text: &Option<String>| {
            let text = fold_search(text.as_deref().unwrap_or_default());
            words.iter().filter(|word| has(&text, word)).count()
        };
        let mut found: Vec<(usize, Topic)> = self.known_to(receiver)?.into_iter().map(|t| (2 * hits(&t.title) + hits(&t.summary), t)).collect();
        found.retain(|(hits, _)| *hits > 0 || words.is_empty());
        // stable: among equals the last one talked about stays first
        found.sort_by_key(|(hits, _)| std::cmp::Reverse(*hits));
        Ok(found.into_iter().take(count).map(|(_, topic)| topic).collect())
    }

    /// The conversations without a topic in which something was said, the last one first, each with its [`Self::first_words`].
    pub fn loose(&self) -> Result<Vec<(Conversation, Option<String>)>> {
        let mut stmt = self.conn.prepare_cached(&format!("{CONVERSATION} WHERE topic_id IS NULL AND last_at IS NOT NULL ORDER BY last_at DESC, rowid DESC"))?;
        let rows = stmt.query_map([], read::conversation)?.collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter().map(|c| self.first_words(&c.id).map(|words| (c, words))).collect()
    }

    /// What stands for a conversation that has no title: the first thing the person said in it, or else the first thing the
    /// chat shows, cut like a title. `None` when nothing of that was kept.
    pub fn first_words(&self, conversation: &str) -> Result<Option<String>> {
        let sql = "SELECT text FROM message WHERE conversation_id = ?1 AND shown AND text <> '' ORDER BY role <> 'user', seq LIMIT 1";
        let text: Option<String> = self.conn.prepare_cached(sql)?.query_row([conversation], |r| r.get(0)).optional()?;
        Ok(text.and_then(|text| repair_name(&text, MAX_TITLE)))
    }
}

fn has(text: &str, word: &str) -> bool {
    match word.chars().count() < SHORT {
        true => text.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(word)),
        false => text.contains(word),
    }
}
