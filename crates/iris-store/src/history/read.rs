//! Reading the history.

use super::words::words;
use super::{Content, Error, Message, Result, Table};
use rusqlite::types::Type;
use rusqlite::{named_params, params, Connection, OptionalExtension, Row};
use serde_json::Value;

words! {
    /// Where the run after a conversation stands.
    Processed {
        Open = "open",
        Done = "done",
        /// It failed too often and is not tried again.
        GivenUp = "given_up",
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Topic {
    pub id: String,
    /// `None` until somebody gives one, and again when what the model made it from was deleted.
    pub title: Option<String>,
    /// The person gave the title. Then only the person changes it.
    pub named_by_user: bool,
    pub summary: Option<String>,
    pub pinned: bool,
    pub archived: bool,
    pub last_active_at: i64,
}

/// One sitting.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversation {
    pub id: String,
    pub topic: Option<String>,
    pub started_at: i64,
    /// `None` while it goes on.
    pub ended_at: Option<i64>,
    /// When its last message came.
    pub last_at: Option<i64>,
    pub summary: Option<String>,
    /// The provider it was held with; `None` while everything stayed on the device.
    pub receiver: Option<String>,
    pub processed: Processed,
    /// Changes with whatever makes a summary that was begun before outdated ([`super::Writer::conclude`]).
    pub(super) revision: i64,
}

/// Which messages to read.
#[derive(Debug, Clone, Copy)]
pub enum Scope<'a> {
    Everything,
    Topic(&'a str),
    Conversation(&'a str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// Oldest first.
    pub messages: Vec<Message>,
    /// The `before` that reads on to the messages before these; `None` when there are none.
    pub earlier: Option<i64>,
}

/// Reads the history, inside a change also what that change has done so far.
pub struct Reader<'a> {
    pub(super) conn: &'a Connection,
}

pub(super) const TOPIC: &str = "SELECT id, title, named_by_user, summary, pinned, archived, last_active_at FROM topic";
pub(super) const CONVERSATION: &str = "SELECT id, topic_id, started_at, ended_at, \
    (SELECT at FROM message WHERE conversation_id = conversation.id ORDER BY seq DESC LIMIT 1) AS last_at, \
    summary, receiver, processed, revision FROM conversation";

impl<'a> Reader<'a> {
    pub(super) fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// The last `count` messages that lie before the place `before`, or the last ones of all. With `hidden` also those
    /// the chat does not show. Because a page ends at a place and not at a number of pages, messages that come or go in
    /// the meantime neither repeat nor skip one.
    pub fn page(&self, scope: Scope, hidden: bool, before: Option<i64>, count: usize) -> Result<Page> {
        let (of, id) = match scope {
            Scope::Everything => ("AND :id IS NULL", None),
            Scope::Topic(id) => ("AND conversation_id IN (SELECT id FROM conversation WHERE topic_id = :id)", Some(id)),
            Scope::Conversation(id) => ("AND conversation_id = :id", Some(id)),
        };
        let sql = format!("SELECT * FROM message WHERE place < :before AND (shown OR :hidden) {of} ORDER BY place DESC LIMIT :count");
        let mut stmt = self.conn.prepare_cached(&sql)?;
        // one more than asked for, to know whether there are any before
        let limit = i64::try_from(count).unwrap_or(i64::MAX).saturating_add(1);
        let rows = stmt.query_map(named_params! {":before": before.unwrap_or(i64::MAX), ":hidden": hidden, ":id": id, ":count": limit}, message)?;
        let mut messages = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let more = messages.len() > count;
        messages.truncate(count);
        messages.reverse();
        let earlier = if more { messages.first().map(|m| m.place).or(before).or(Some(i64::MAX)) } else { None };
        Ok(Page { messages, earlier })
    }

    pub fn message(&self, id: &str) -> Result<Message> {
        let found = self.conn.prepare_cached("SELECT * FROM message WHERE id = ?1")?.query_row([id], message).optional()?;
        found.ok_or_else(|| Error::not_found(Table::Message, id))
    }

    pub fn conversation(&self, id: &str) -> Result<Conversation> {
        let found = self.conn.prepare_cached(&format!("{CONVERSATION} WHERE id = ?1"))?.query_row([id], conversation).optional()?;
        found.ok_or_else(|| Error::not_found(Table::Conversation, id))
    }

    /// The conversation that has not ended, however long nothing was said in it ([`super::Writer::go_on`]).
    pub fn running(&self) -> Result<Option<Conversation>> {
        Ok(self.conn.prepare_cached(&format!("{CONVERSATION} WHERE ended_at IS NULL"))?.query_row([], conversation).optional()?)
    }

    /// The conversations of a topic, or those without one, in the order they began.
    pub fn conversations(&self, topic: Option<&str>) -> Result<Vec<Conversation>> {
        let mut stmt = self.conn.prepare_cached(&format!("{CONVERSATION} WHERE topic_id IS ?1 ORDER BY started_at, rowid"))?;
        let rows = stmt.query_map(params![topic], conversation)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn topic(&self, id: &str) -> Result<Topic> {
        let found = self.conn.prepare_cached(&format!("{TOPIC} WHERE id = ?1"))?.query_row([id], topic).optional()?;
        found.ok_or_else(|| Error::not_found(Table::Topic, id))
    }

    /// Every topic: pinned ones first, then by when something was last said.
    pub fn topics(&self) -> Result<Vec<Topic>> {
        let mut stmt = self.conn.prepare_cached(&format!("{TOPIC} ORDER BY pinned DESC, last_active_at DESC, rowid DESC"))?;
        let rows = stmt.query_map([], topic)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

pub(super) fn message(r: &Row) -> rusqlite::Result<Message> {
    Ok(Message {
        id: r.get("id")?,
        place: r.get("place")?,
        conversation: r.get("conversation_id")?,
        seq: r.get("seq")?,
        at: r.get("at")?,
        content: Content {
            role: r.get("role")?,
            source: r.get("source")?,
            text: r.get("text")?,
            tool_calls: json(r, "tool_calls")?,
            action: r.get("action")?,
            result: json(r, "result")?,
            shown: r.get("shown")?,
            informed: r.get("informed")?,
            state: r.get("state")?,
            answers: r.get("answers")?,
            local: r.get("local")?,
            marks: match json(r, "marks")? {
                Some(marks) => serde_json::from_value(marks).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, Type::Text, e.into()))?,
                None => Vec::new(),
            },
        },
        omitted: r.get("omitted")?,
        heard: r.get::<_, Option<i64>>("heard")?.and_then(|heard| usize::try_from(heard).ok()),
    })
}

fn json(r: &Row, column: &str) -> rusqlite::Result<Option<Value>> {
    let Some(text) = r.get::<_, Option<String>>(column)? else { return Ok(None) };
    serde_json::from_str(&text).map(Some).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, Type::Text, e.into()))
}

pub(super) fn conversation(r: &Row) -> rusqlite::Result<Conversation> {
    Ok(Conversation {
        id: r.get("id")?,
        topic: r.get("topic_id")?,
        started_at: r.get("started_at")?,
        ended_at: r.get("ended_at")?,
        last_at: r.get("last_at")?,
        summary: r.get("summary")?,
        receiver: r.get("receiver")?,
        processed: r.get("processed")?,
        revision: r.get("revision")?,
    })
}

pub(super) fn topic(r: &Row) -> rusqlite::Result<Topic> {
    Ok(Topic {
        id: r.get("id")?,
        title: r.get("title")?,
        named_by_user: r.get("named_by_user")?,
        summary: r.get("summary")?,
        pinned: r.get("pinned")?,
        archived: r.get("archived")?,
        last_active_at: r.get("last_active_at")?,
    })
}
