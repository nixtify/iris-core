//! Topics: their titles, which conversations belong to them, and what the run after a conversation makes of it.

use super::read::Processed;
use super::{Conversation, Error, Result, Table, Writer};
use crate::text::{clean_name, repair_name};
use rusqlite::{params, ToSql};
use uuid::Uuid;

/// Longest title, in characters.
pub const MAX_TITLE: usize = 80;

/// What the run after a conversation made of it.
#[derive(Debug, Clone, Copy)]
pub struct Digest<'a> {
    /// Sums up the messages of this conversation and nothing else, or deleting another one would not reach it.
    pub summary: &'a str,
    /// `None` leaves the conversation where it is.
    pub topic: Option<TopicDigest<'a>>,
}

#[derive(Debug, Clone, Copy)]
pub struct TopicDigest<'a> {
    /// The topic the conversation belongs to; [`Writer::new_topic`] makes one.
    pub id: &'a str,
    /// Ignored when the person has named the topic, or when nothing of it can be a title.
    pub title: &'a str,
    /// Sums up what the topic's summary said until now and this conversation, and nothing of other topics, or deleting
    /// something there would not reach it.
    pub summary: &'a str,
}

impl Writer<'_> {
    /// A topic without a title and without conversations.
    pub fn new_topic(&mut self) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        self.conn.execute("INSERT INTO topic(id, last_active_at) VALUES (?1, ?2)", params![id, self.now])?;
        Ok(id)
    }

    /// The person gives the title. From now on only the person changes it.
    pub fn rename_topic(&mut self, topic: &str, title: &str) -> Result<()> {
        let title = clean_name(title, MAX_TITLE).map_err(Error::Title)?;
        self.set_topic(topic, "title = ?2, named_by_user = 1", &title)
    }

    pub fn pin_topic(&mut self, topic: &str, pinned: bool) -> Result<()> {
        self.set_topic(topic, "pinned = ?2", &pinned)
    }

    pub fn archive_topic(&mut self, topic: &str, archived: bool) -> Result<()> {
        self.set_topic(topic, "archived = ?2", &archived)
    }

    fn set_topic(&self, topic: &str, set: &str, value: &dyn ToSql) -> Result<()> {
        match self.conn.execute(&format!("UPDATE topic SET {set} WHERE id = ?1"), params![topic, value])? {
            0 => Err(Error::not_found(Table::Topic, topic)),
            _ => Ok(()),
        }
    }

    /// Moves a conversation to a new topic with this title, which the person gave.
    pub fn file_in_new(&mut self, conversation: &str, title: &str) -> Result<String> {
        let topic = self.new_topic()?;
        self.rename_topic(&topic, title)?;
        self.file(conversation, Some(&topic))?;
        Ok(topic)
    }

    /// The person moves a conversation to a topic, or takes it out of any; then it stays without one. The topic it leaves loses what the model made with it, and the run
    /// after the conversation is due again to tell the other one. When a topic was taken up, it is so no longer.
    pub fn file(&mut self, conversation: &str, topic: Option<&str>) -> Result<()> {
        let taken_out = topic.is_none() && self.conversation(conversation)?.topic.is_some();
        self.move_to(conversation, topic)?;
        let sql = "UPDATE conversation SET unfiled = iif(?2 IS NOT NULL, 0, unfiled OR ?3) WHERE id = ?1";
        self.conn.execute(sql, params![conversation, topic, taken_out])?;
        Ok(())
    }

    /// [`Self::file`] without saying anything about what the person wants.
    pub(super) fn move_to(&mut self, conversation: &str, topic: Option<&str>) -> Result<()> {
        let before = self.conversation(conversation)?;
        if before.topic.as_deref() == topic {
            return Ok(());
        }
        if let Some(topic) = topic {
            self.topic(topic)?;
        }
        // the summary of the topic it comes to does not know of it yet
        let sql = "UPDATE conversation SET topic_id = ?2, revision = revision + 1,
            processed = iif(?2 IS NOT NULL AND processed = 'done', 'open', processed) WHERE id = ?1";
        self.conn.execute(sql, params![conversation, topic])?;
        self.conn.execute("DELETE FROM taken_up WHERE conversation_id = ?1", [conversation])?;
        self.left(&before)?;
        self.refresh_activity(topic)
    }

    /// Keeps what the run after a conversation made of `seen`, the conversation as it was when the run read it: in the same
    /// [`super::History::read`] as its messages and everything about topics that the run goes by. If a message was added
    /// since, or the conversation was moved, or anything at all was deleted, that is [`Error::Changed`] and nothing is
    /// kept: a summary must not bring back what was deleted while the model was writing it. The run then starts over.
    pub fn conclude(&mut self, seen: &Conversation, digest: &Digest) -> Result<()> {
        if self.conversation(&seen.id)?.revision != seen.revision {
            return Err(Error::Changed(seen.id.clone()));
        }
        if let Some(topic) = &digest.topic {
            self.move_to(&seen.id, Some(topic.id))?;
            self.conn.execute("UPDATE topic SET summary = ?2 WHERE id = ?1", [topic.id, topic.summary])?;
            if let Some(title) = repair_name(topic.title, MAX_TITLE) {
                self.conn.execute("UPDATE topic SET title = ?2 WHERE id = ?1 AND named_by_user = 0", [topic.id, &title])?;
            }
        }
        self.conn.execute("UPDATE conversation SET summary = ?2 WHERE id = ?1", [&seen.id, digest.summary])?;
        self.set_processed(&seen.id, Processed::Done)
    }

    /// The run after the conversation failed too often. A new message in it gives it another try.
    pub fn give_up(&mut self, conversation: &str) -> Result<()> {
        self.set_processed(&self.conversation(conversation)?.id, Processed::GivenUp)
    }

    fn set_processed(&self, conversation: &str, processed: Processed) -> Result<()> {
        self.conn.execute("UPDATE conversation SET processed = ?2, attempts = 0 WHERE id = ?1", params![conversation, processed])?;
        Ok(())
    }

    /// A topic was last active when something was last said in it. One without conversations keeps its time.
    pub(super) fn refresh_activity(&self, topic: Option<&str>) -> Result<()> {
        let sql = "UPDATE topic SET last_active_at = coalesce(
            (SELECT max(message.at) FROM message JOIN conversation ON conversation.id = conversation_id WHERE topic_id = topic.id),
            last_active_at) WHERE id = ?1";
        self.conn.execute(sql, [topic])?;
        Ok(())
    }
}
