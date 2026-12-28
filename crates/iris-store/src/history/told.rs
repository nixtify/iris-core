//! What of a conversation a model may read.

use super::read::message;
use super::{Error, Message, Reader, Result, Table};
use rusqlite::{params, OptionalExtension};

/// A message of the person counts from when it is answered: only then is it known whether the line stays on the phone.
/// So one that was never answered, because the answer failed or the app died, is read by nobody, and neither is one
/// with an answer that is `local`. An answer goes with what it answers, and one that answers nothing is not read. What
/// the person said into the work on a question ([`Content::answers`](super::Content::answers) of their message) goes
/// with that question.
const TOLD: &str = "SELECT m.* FROM message AS m JOIN message AS asked
    ON asked.place = iif(m.role = 'user', coalesce(m.answers, m.place), m.answers) AND asked.role = 'user'
    WHERE m.conversation_id = ?1 AND m.place < ?2 AND (m.role = 'user' OR (m.role = 'assistant' AND m.state = 'complete'))
    AND EXISTS (SELECT 1 FROM message WHERE answers = asked.place AND role = 'assistant' AND state = 'complete')
    AND NOT EXISTS (SELECT 1 FROM message WHERE answers = asked.place AND local)
    ORDER BY asked.place DESC, m.place DESC LIMIT ?3";

impl Reader<'_> {
    /// The message at `place`.
    pub fn at(&self, place: i64) -> Result<Message> {
        let found = self.conn.prepare_cached("SELECT * FROM message WHERE place = ?1")?.query_row([place], message).optional()?;
        found.ok_or_else(|| Error::not_found(Table::Message, &place.to_string()))
    }

    /// The last `count` messages of `conversation` before the place `before` that a model may read ([`TOLD`]), each
    /// question right before its answers.
    pub fn told(&self, conversation: &str, before: i64, count: usize) -> Result<Vec<Message>> {
        let mut stmt = self.conn.prepare_cached(TOLD)?;
        let limit = i64::try_from(count).unwrap_or(i64::MAX);
        let rows = stmt.query_map(params![conversation, before, limit], message)?;
        let mut messages = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        messages.reverse();
        Ok(messages)
    }
}
