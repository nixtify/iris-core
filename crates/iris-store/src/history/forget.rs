//! Deleting. What the model made out of the deleted text goes with it: the summary of the conversation, and the summary
//! and the title of its topic. What the person wrote stays, such as a title they gave.

use super::after::READABLE;
use super::{Conversation, Error, Result, Table, Writer};

impl Writer<'_> {
    /// Deletes a message. A conversation that has ended goes with its last one.
    pub fn forget_message(&mut self, id: &str) -> Result<()> {
        let conversation = self.conversation(&self.message(id)?.conversation)?;
        self.drop_messages("id = ?1", id)?;
        if conversation.ended_at.is_some() && self.conversation(&conversation.id)?.last_at.is_none() {
            return self.forget_conversation(&conversation.id);
        }
        // a run that was given up stays given up: there is less to read than before, not more
        let sql = "UPDATE conversation SET summary = NULL, processed = iif(processed = 'done', 'open', processed) WHERE id = ?1";
        self.conn.execute(sql, [&conversation.id])?;
        self.left(&conversation)
    }

    pub fn forget_conversation(&mut self, id: &str) -> Result<()> {
        let conversation = self.conversation(id)?;
        self.drop_messages("conversation_id = ?1", id)?;
        self.drop_empty(&conversation)
    }

    /// Deletes a conversation without messages.
    pub(super) fn drop_empty(&mut self, conversation: &Conversation) -> Result<()> {
        self.conn.execute("DELETE FROM conversation WHERE id = ?1", [&conversation.id])?;
        self.left(conversation)
    }

    /// Deletes a topic with all its conversations.
    pub fn forget_topic(&mut self, id: &str) -> Result<()> {
        self.drop_messages("conversation_id IN (SELECT id FROM conversation WHERE topic_id = ?1)", id)?;
        self.conn.execute("DELETE FROM conversation WHERE topic_id = ?1", [id])?;
        match self.conn.execute("DELETE FROM topic WHERE id = ?1", [id])? {
            0 => Err(Error::not_found(Table::Topic, id)),
            _ => Ok(()),
        }
    }

    pub fn forget_everything(&mut self) -> Result<()> {
        self.drop_messages("?1 = ''", "")?;
        self.conn.execute_batch("DELETE FROM conversation; DELETE FROM topic;")?;
        Ok(())
    }

    /// Deletes the messages that fit `which`, with `?1` for `value`, and their pieces in the search index.
    fn drop_messages(&mut self, which: &str, value: &str) -> Result<()> {
        self.forgot = true;
        let sql = format!("SELECT count(*), (SELECT count(*) FROM message) FROM message WHERE {which}");
        let (going, all): (i64, i64) = self.conn.query_row(&sql, [value], |r| Ok((r.get(0)?, r.get(1)?)))?;
        // Taking a message out of the index costs about a hundred times what building it anew does for each one that stays.
        let rebuild = going * 100 > all;
        if !rebuild {
            // while the messages are still there, because the index reads from them what it has to take out
            self.conn.execute(&format!("DELETE FROM message_fts WHERE rowid IN (SELECT place FROM message WHERE {which})"), [value])?;
        }
        self.conn.execute(&format!("DELETE FROM message WHERE {which}"), [value])?;
        if rebuild {
            self.conn.execute("INSERT INTO message_fts(message_fts) VALUES ('rebuild')", [])?;
        }
        self.restart_runs()
    }

    /// No run that is under way may save its result: it may have read what has just gone, whichever conversation it is
    /// for. To file one, a run reads the titles and summaries of any topic.
    fn restart_runs(&self) -> Result<()> {
        self.conn.execute("UPDATE conversation SET revision = revision + 1", [])?;
        Ok(())
    }

    /// Brings the topic up to date that `conversation` (as it was before) has left, or in which it has lost a message.
    pub(super) fn left(&mut self, conversation: &Conversation) -> Result<()> {
        let Some(topic) = conversation.topic.as_deref() else { return Ok(()) };
        // The run after a conversation sums it up and tells the topic about it. Without that the topic has heard nothing:
        // taking back "continue with this topic" costs it nothing.
        if conversation.summary.is_some() {
            self.forgot = true;
            self.conn.execute("UPDATE topic SET summary = NULL, title = iif(named_by_user, title, NULL) WHERE id = ?1", [topic])?;
            self.restart_runs()?;
            // the run after the latest conversation that can have one gives the topic a new title and summary
            let sql = "UPDATE conversation SET processed = 'open' WHERE id = (SELECT id FROM conversation
                WHERE topic_id = ?1 AND ended_at IS NOT NULL AND processed <> 'given_up'
                ORDER BY receiver IS NOT NULL AND {READABLE} DESC, ended_at DESC, rowid DESC LIMIT 1)";
            self.conn.execute(&sql.replace("{READABLE}", READABLE), [topic])?;
        }
        // without conversations only a topic the person named means something
        let sql = "DELETE FROM topic WHERE id = ?1 AND named_by_user = 0 AND NOT EXISTS (SELECT 1 FROM conversation WHERE topic_id = ?1)";
        self.conn.execute(sql, [topic])?;
        self.refresh_activity(Some(topic))
    }
}
