//! Writing: conversations and their messages. What is deleted is in `forget`, what topics are about in `topics`.

use super::message::text_of;
use super::{Content, Conversation, Error, Message, Reader, Result};
use rusqlite::{named_params, params, Connection};
use uuid::Uuid;

/// One change of the history. It can read too, and sees what it has done so far.
pub struct Writer<'a> {
    pub(super) reader: Reader<'a>,
    pub(super) now: i64,
    /// Something was deleted, so its text has to go from the log as well.
    pub(super) forgot: bool,
}

impl<'a> std::ops::Deref for Writer<'a> {
    type Target = Reader<'a>;

    fn deref(&self) -> &Reader<'a> {
        &self.reader
    }
}

impl<'a> Writer<'a> {
    pub(super) fn new(conn: &'a Connection, now: i64) -> Self {
        Self { reader: Reader::new(conn), now, forgot: false }
    }

    /// Begins a conversation. The one that went on until now ends.
    pub fn begin(&mut self) -> Result<Conversation> {
        self.end()?;
        let id = Uuid::new_v4().to_string();
        self.conn.execute("INSERT INTO conversation(id, started_at) VALUES (?1, ?2)", params![id, self.now])?;
        self.conversation(&id)
    }

    /// Ends the conversation that goes on, if there is one. It ended with its last message, however long ago that was; one
    /// in which nothing was said, or nothing is left, goes.
    pub fn end(&mut self) -> Result<()> {
        let Some(running) = self.running()? else { return Ok(()) };
        match running.last_at {
            Some(at) => {
                self.conn.execute("UPDATE conversation SET ended_at = ?2 WHERE id = ?1", params![running.id, at])?;
                Ok(())
            }
            None => self.forget_conversation(&running.id),
        }
    }

    /// Notes the provider before something of the conversation is sent to it. A conversation has one receiver: whoever
    /// wants to go on with another begins a new one.
    pub fn send_to(&mut self, conversation: &str, receiver: &str) -> Result<()> {
        let sql = "UPDATE conversation SET receiver = ?2 WHERE id = ?1 AND (receiver IS NULL OR receiver = ?2)";
        if self.conn.prepare_cached(sql)?.execute([conversation, receiver])? == 0 {
            return Err(Error::OtherReceiver(self.conversation(conversation)?.id));
        }
        Ok(())
    }

    /// Adds a message at the end of a conversation. What the person says is written before the model is asked, the answer
    /// as soon as it is there, so a crash costs half an answer at most. An answer that comes after its conversation has
    /// ended still belongs to it, and the run after the conversation is due again.
    pub fn add(&mut self, conversation: &str, content: &Content) -> Result<Message> {
        let conversation = self.conversation(conversation)?;
        let tool_calls = match &content.tool_calls {
            Some(calls) => Some(text_of(calls).ok_or_else(|| Error::Invalid { rule: "message_tool_calls".into() })?),
            None => None,
        };
        let (result, omitted) = content.kept_result();
        let id = Uuid::new_v4().to_string();
        let sql = "INSERT INTO message(id, conversation_id, seq, at, role, source, text, tool_calls, action, result, omitted, shown, informed, state)
            SELECT :id, :conversation, coalesce(max(seq), 0) + 1, :at, :role, :source, :text, :tool_calls, :action, :result, :omitted, :shown, :informed, :state
            FROM message WHERE conversation_id = :conversation";
        self.conn.prepare_cached(sql)?.execute(named_params! {
            ":id": id,
            ":conversation": conversation.id,
            ":at": self.now,
            ":role": content.role,
            ":source": content.source,
            ":text": content.text,
            ":tool_calls": tool_calls,
            ":action": content.action,
            ":result": result,
            ":omitted": omitted,
            ":shown": content.shown,
            ":informed": content.informed,
            ":state": content.state,
        })?;
        let sql = "UPDATE conversation SET ended_at = iif(ended_at IS NULL, NULL, ?2), processed = 'open', revision = revision + 1 WHERE id = ?1";
        self.conn.prepare_cached(sql)?.execute(params![conversation.id, self.now])?;
        self.conn.prepare_cached("UPDATE topic SET last_active_at = ?2 WHERE id = ?1")?.execute(params![conversation.topic, self.now])?;
        self.message(&id)
    }
}
