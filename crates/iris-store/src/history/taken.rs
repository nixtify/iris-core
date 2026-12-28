//! A topic taken up again: from then on the conversation belongs to it, and the model gets to know what was said about it
//! ([`Reader::recall`]). The person does that in the list of topics, the model when the person asks about one.

use super::write::PAUSE_MS;
use super::words::words;
use super::{Conversation, Error, Message, Reader, Result, Table, Topic, Writer};
use rusqlite::{named_params, params, OptionalExtension};
use uuid::Uuid;

/// Most messages of the last conversation about a topic that go along when it is taken up again.
pub const MAX_RECALLED: usize = 12;

words! {
    /// Who has taken a topic up.
    By {
        Person = "person",
        Model = "model",
    }
}

/// The topic that the conversation that goes on has taken up.
#[derive(Debug, Clone, PartialEq)]
pub struct TakenUp {
    /// Each time has its own, also when it is the same topic again.
    pub id: String,
    pub conversation: String,
    pub topic: Topic,
    pub by: By,
    /// The provider it was taken up for.
    pub receiver: Option<String>,
    told: Vec<String>,
    topic_before: Option<String>,
    conversation_before: Option<String>,
}

/// What the model gets to know when a topic is taken up again.
#[derive(Debug, Clone, PartialEq)]
pub struct Recall {
    pub topic: Topic,
    /// The last conversation about it. Its summary is `None` until the run after it was there.
    pub last: Option<Conversation>,
    /// The last messages of `last` that the chat shows, oldest first, at most [`MAX_RECALLED`]. What the phone answered is
    /// among them: the model gets to know its action and never its text.
    pub messages: Vec<Message>,
    /// Whether a summary here may repeat words of others: one of the answers it was made from may do so.
    pub informed: bool,
}

impl Reader<'_> {
    /// The topic that the conversation that goes on has taken up, until it ends or that is taken back.
    pub fn taken_up(&self) -> Result<Option<TakenUp>> {
        let sql = "SELECT taken_up.*, conversation.topic_id FROM taken_up JOIN conversation ON conversation.id = conversation_id";
        let row = self.conn.prepare_cached(sql)?.query_row([], |r| {
            Ok((
                r.get::<_, String>("topic_id")?,
                r.get("id")?,
                r.get("conversation_id")?,
                r.get("taken_by")?,
                r.get("receiver")?,
                r.get::<_, String>("told")?,
                r.get("topic_before")?,
                r.get("conversation_before")?,
            ))
        });
        let Some((topic, id, conversation, by, receiver, told, topic_before, conversation_before)) = row.optional()? else { return Ok(None) };
        let told = serde_json::from_str(&told).unwrap_or_default();
        Ok(Some(TakenUp { id, conversation, topic: self.topic(&topic)?, by, receiver, told, topic_before, conversation_before }))
    }

    /// What `receiver` gets to know about the topic that was taken up. `None` when none was, or when it was for another
    /// provider. What stayed on the device is never in it. What was said with another provider is only when the person took
    /// the topic up: they were asked before ([`Reader::receivers`]).
    pub fn recall(&self, receiver: &str) -> Result<Option<Recall>> {
        let Some(taken) = self.taken_up()? else { return Ok(None) };
        let may = match (taken.by, taken.receiver.as_deref()) {
            (_, Some(other)) if other != receiver => false,
            (By::Person, Some(_)) => self.receivers(&taken.topic.id)?.iter().all(|r| r == receiver || taken.told.contains(r)),
            _ => self.may_know(&taken.topic.id, receiver)?,
        };
        if !may {
            return Ok(None);
        }
        let mut earlier = self.conversations(Some(&taken.topic.id))?;
        earlier.retain(|c| c.id != taken.conversation && c.receiver.is_some());
        earlier.sort_by_key(|c| std::cmp::Reverse(c.last_at));
        // one of which nothing may be read, such as a request that failed, is not the last one
        let (mut last, mut messages) = (None, Vec::new());
        for conversation in earlier {
            messages = self.told(&conversation.id, i64::MAX, MAX_RECALLED)?;
            if !messages.is_empty() {
                last = Some(conversation);
                break;
            }
        }
        let informed = self.informed(&taken.topic.id)?;
        Ok(Some(Recall { topic: taken.topic, last, messages, informed }))
    }

    /// Whether a summary of the topic may repeat words of others: an answer under it may, or the run read some in another topic.
    /// An answer of the phone does not count: no summary knows more of it than its action.
    pub fn informed(&self, topic: &str) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM message JOIN conversation ON conversation.id = conversation_id
            WHERE topic_id = ?1 AND source = 'model' AND role = 'assistant' AND informed IS NOT 0)
            OR EXISTS (SELECT 1 FROM conversation WHERE topic_id = ?1 AND read_others AND summary IS NOT NULL)";
        Ok(self.conn.prepare_cached(sql)?.query_row([topic], |r| r.get(0))?)
    }
}

impl Writer<'_> {
    /// The person takes a topic up for `receiver`, after they agreed to what [`Reader::receivers`] says. What was said
    /// until now stays where it is, and a new conversation begins. What is said next belongs to the topic.
    ///
    /// Nothing is begun anew when the topic is taken up already, as when two windows do it at once; only what they have
    /// agreed to is noted again.
    pub fn take_up(&mut self, topic: &str, receiver: Option<&str>) -> Result<TakenUp> {
        let told = self.receivers(topic)?;
        let running = self.running()?.filter(|c| self.goes_on(c));
        if let Some(same) = self.same(running.as_ref(), topic, receiver)? {
            let sql = "UPDATE taken_up SET told = ?1, taken_by = 'person'";
            self.conn.execute(sql, [serde_json::json!(told).to_string()])?;
            return Ok(TakenUp { by: By::Person, told, ..same });
        }
        let taken = self.taken_up()?;
        let (conversation, topic_before, conversation_before) = match running {
            // nothing was said in it, so whatever was before it is still what was before
            Some(empty) if empty.last_at.is_none() => {
                let (topic_before, before) = taken.map_or((empty.topic, None), |t| (t.topic_before, t.conversation_before));
                (empty.id, topic_before, before)
            }
            Some(running) => (self.begin()?.id, None, Some(running.id)),
            None => (self.begin()?.id, None, None),
        };
        self.note_taken(topic, By::Person, receiver, &told, conversation, topic_before, conversation_before)
    }

    /// The model takes a topic up, because the person has just asked about it in the conversation `asked_in`, which moves
    /// there with that question. To the model a topic that another provider knows does not exist ([`Reader::may_know`]).
    /// [`Error::Changed`] when that conversation does not go on any more, and [`Error::OtherReceiver`] when it is another
    /// provider's.
    pub fn take_up_asked(&mut self, asked_in: &str, topic: &str, receiver: &str) -> Result<TakenUp> {
        let told = self.receivers(topic)?;
        if told != [receiver] {
            return Err(Error::not_found(Table::Topic, topic));
        }
        let Some(running) = self.running()?.filter(|c| c.id == asked_in) else { return Err(Error::Changed(asked_in.into())) };
        if running.receiver.as_deref().is_some_and(|r| r != receiver) {
            return Err(Error::OtherReceiver(running.id));
        }
        if let Some(same) = self.same(Some(&running), topic, Some(receiver))? {
            return Ok(same);
        }
        let taken = self.taken_up()?;
        let (topic_before, conversation_before) = match taken {
            Some(taken) if running.last_at.is_none() => (taken.topic_before, taken.conversation_before),
            _ => (running.topic, None),
        };
        self.note_taken(topic, By::Model, Some(receiver), &told, running.id, topic_before, conversation_before)
    }

    /// What is taken up already, when it is this topic for this provider in the conversation that goes on.
    fn same(&self, running: Option<&Conversation>, topic: &str, receiver: Option<&str>) -> Result<Option<TakenUp>> {
        Ok(self.taken_up()?.filter(|t| running.is_some_and(|c| c.id == t.conversation) && t.topic.id == topic && t.receiver.as_deref() == receiver))
    }

    #[allow(clippy::too_many_arguments)]
    fn note_taken(&mut self, topic: &str, by: By, receiver: Option<&str>, told: &[String], conversation: String, topic_before: Option<String>, conversation_before: Option<String>) -> Result<TakenUp> {
        self.move_to(&conversation, Some(topic))?;
        self.conn.execute("UPDATE conversation SET unfiled = 0 WHERE id = ?1", [&conversation])?;
        self.let_go()?;
        // filing it may have removed the topic it was in, when nobody had named that
        let topic_before = topic_before.filter(|before| self.topic(before).is_ok());
        let sql = "INSERT INTO taken_up(conversation_id, id, taken_by, receiver, told, topic_before, conversation_before)
            VALUES (:conversation, :id, :by, :receiver, :told, :topic_before, :conversation_before)";
        self.conn.execute(
            sql,
            named_params! {
                ":conversation": conversation,
                ":id": Uuid::new_v4().to_string(),
                ":by": by,
                ":receiver": receiver,
                ":told": serde_json::json!(told).to_string(),
                ":topic_before": topic_before,
                ":conversation_before": conversation_before,
            },
        )?;
        self.taken_up()?.ok_or_else(|| Error::not_found(Table::Conversation, &conversation))
    }

    /// Takes that back: the conversation belongs to where it did before, and the model gets to know nothing of the topic any
    /// more. When nothing was said in it yet, the conversation that ended for it goes on. Does nothing when no topic is taken up.
    pub fn take_back(&mut self) -> Result<()> {
        let Some(taken) = self.taken_up()? else { return Ok(()) };
        self.let_go()?;
        let conversation = self.conversation(&taken.conversation)?;
        match &taken.conversation_before {
            Some(before) if conversation.last_at.is_none() => {
                self.drop_empty(&conversation)?;
                self.go_back_to(before)
            }
            _ => self.move_to(&conversation.id, taken.topic_before.as_deref()),
        }
    }

    /// Reopens a conversation. A run that has begun for it is outdated.
    fn go_back_to(&mut self, conversation: &str) -> Result<()> {
        let sql = "UPDATE conversation SET ended_at = NULL, processed = 'open', revision = revision + 1 WHERE id = ?1";
        self.conn.execute(sql, [conversation])?;
        Ok(())
    }

    /// No topic is taken up any more. What was said stays where it is.
    pub(super) fn let_go(&self) -> Result<()> {
        self.conn.execute("DELETE FROM taken_up", params![])?;
        Ok(())
    }

    /// Whether what is said now would still belong to it, as far as the time goes.
    pub(super) fn goes_on(&self, running: &Conversation) -> bool {
        // in both directions, or a clock that was once far ahead would keep the conversation going until then
        self.now.abs_diff(running.last_at.unwrap_or(running.started_at)) <= PAUSE_MS.unsigned_abs()
    }
}
