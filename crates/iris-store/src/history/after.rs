//! The run after a conversation: which conversations are due, what the model has to read for one, and how what it answers
//! is kept. Who the model is and how it is asked, this does not know.

use super::{Conversation, Digest, Error, History, Message, Processed, Reader, Result, Table, Topic, TopicDigest, Writer, MAX_TITLE};
use crate::text::repair_name;
use rusqlite::params;

/// So often a run may get no usable answer before its conversation is given up.
pub const MAX_ATTEMPTS: i64 = 3;
/// Most messages of a conversation that a run reads, the last ones.
const MAX_READ: usize = 200;
/// Most topics a run may choose from, the last ones talked about.
const MAX_CHOICE: usize = 20;
/// Most summaries of other conversations a run reads to sum up a topic anew.
const MAX_ANEW: usize = 6;
/// So often a run begins anew because something was deleted, added or moved meanwhile. After that it waits for the next time.
const MAX_ANEW_RUNS: usize = 3;

/// What a run reads about one conversation, all from the same moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub conversation: Conversation,
    /// What the chat shows of it, oldest first. The model gets to know the action of an answer of the phone, never its text.
    pub messages: Vec<Message>,
    pub place: Place,
}

/// Where the conversation belongs.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// Nowhere yet: the run chooses one of these topics, or makes a new one.
    Open(Vec<Topic>),
    /// Into this topic, because somebody has put it there.
    Fixed {
        topic: Topic,
        /// The summaries of its other conversations, oldest first, when the topic has none: something it was made from was
        /// deleted or moved away. Empty otherwise.
        others: Vec<String>,
    },
    /// Into a topic that this provider must not know. The run only sums up the conversation.
    Untold,
}

/// What a run made of a conversation.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub summary: String,
    /// Needed for [`Place::Open`] and [`Place::Fixed`], ignored for [`Place::Untold`].
    pub topic: Option<MadeTopic>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MadeTopic {
    /// The id of one of the topics to choose from; `None` for a new one. Ignored when the place is fixed.
    pub id: Option<String>,
    pub title: String,
    /// Sums up what the topic's summary said until now and this conversation.
    pub summary: String,
}

/// Why a run made nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// The answer cannot be used. That counts ([`MAX_ATTEMPTS`]).
    Unusable,
    /// There was no answer: no network, no credit, or the person wants to say something. It counts for nothing, and no other
    /// conversation is tried now.
    Unanswered,
}

impl Reader<'_> {
    /// The conversations whose run is due, the oldest first: those held with `receiver`, which are the only ones it may read.
    /// What stayed on the device never leaves it, and a conversation of which no line may be read is not due.
    pub fn due(&self, receiver: &str) -> Result<Vec<String>> {
        let sql = "SELECT id FROM conversation WHERE processed = 'open' AND ended_at IS NOT NULL AND receiver = ?1
            AND EXISTS (SELECT 1 FROM message AS a WHERE a.conversation_id = conversation.id AND a.role = 'assistant' AND a.state = 'complete'
                AND a.answers IS NOT NULL AND NOT EXISTS (SELECT 1 FROM message WHERE answers = a.answers AND local))
            ORDER BY ended_at, rowid";
        let mut stmt = self.conn.prepare_cached(sql)?;
        let rows = stmt.query_map([receiver], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What the run for a conversation reads; `None` when it is not due any more.
    fn case(&self, conversation: &str, receiver: &str) -> Result<Option<Case>> {
        let conversation = match self.conversation(conversation) {
            Err(Error::NotFound { table: Table::Conversation, .. }) => return Ok(None),
            found => found?,
        };
        if conversation.processed != Processed::Open || conversation.ended_at.is_none() || conversation.receiver.as_deref() != Some(receiver) {
            return Ok(None);
        }
        let place = match &conversation.topic {
            None => Place::Open(self.known_to(receiver)?.into_iter().take(MAX_CHOICE).collect()),
            Some(topic) if !self.may_know(topic, receiver)? => Place::Untold,
            Some(topic) => self.fixed(self.topic(topic)?, &conversation)?,
        };
        // only what a model may read: nothing of a line that stays on the phone
        let messages = self.told(&conversation.id, i64::MAX, MAX_READ)?;
        Ok(Some(Case { conversation, messages, place }))
    }

    fn fixed(&self, topic: Topic, conversation: &Conversation) -> Result<Place> {
        let mut others: Vec<String> = Vec::new();
        if topic.summary.is_none() {
            let told = self.conversations(Some(&topic.id))?.into_iter().filter(|c| c.id != conversation.id);
            others = told.filter_map(|c| c.summary).collect();
            others.drain(..others.len().saturating_sub(MAX_ANEW));
        }
        Ok(Place::Fixed { topic, others })
    }
}

impl Writer<'_> {
    /// The run got no usable answer about `seen`. After [`MAX_ATTEMPTS`] it is given up, until a new message comes.
    fn count_attempt(&mut self, seen: &Conversation) -> Result<()> {
        let sql = "UPDATE conversation SET attempts = attempts + 1, processed = iif(attempts + 1 >= ?3, 'given_up', processed)
            WHERE id = ?1 AND revision = ?2 AND processed = 'open'";
        self.conn.execute(sql, params![seen.id, seen.revision, MAX_ATTEMPTS])?;
        Ok(())
    }

    fn keep(&mut self, case: &Case, made: &Made) -> Result<()> {
        let topic = match (&case.place, &made.topic) {
            (Place::Untold, _) | (_, None) => None,
            (Place::Fixed { topic, .. }, Some(made)) => Some((topic.id.clone(), made)),
            (Place::Open(_), Some(made)) => Some((made.id.clone().map_or_else(|| self.new_topic(), Ok)?, made)),
        };
        let topic = topic.as_ref().map(|(id, made)| TopicDigest { id, title: &made.title, summary: &made.summary });
        self.conclude(&case.conversation, &Digest { summary: &made.summary, topic })?;
        let read_others = match &case.place {
            // read again: nothing has changed since, or concluding would have failed
            Place::Open(topics) => topics.iter().map(|t| self.informed(&t.id)).collect::<Result<Vec<_>>>()?.contains(&true),
            _ => false,
        };
        self.conn.execute("UPDATE conversation SET read_others = ?2 WHERE id = ?1", params![case.conversation.id, read_others])?;
        Ok(())
    }
}

impl History {
    /// Runs after the conversations that are due with `receiver`, at most `most` of them. `ask` asks the model. It takes
    /// seconds, and the history can be read and written meanwhile. What it answers is not kept when something was deleted,
    /// added or moved in the meantime; then it is asked again about what is there now, and that is no failure.
    ///
    /// Returns how many conversations were concluded.
    pub fn conclude_due(&self, receiver: &str, most: usize, mut ask: impl FnMut(&Case) -> std::result::Result<Made, Fault>) -> Result<usize> {
        let due = self.read(|r| r.due(receiver))?;
        let mut concluded = 0;
        for id in due.iter().take(most) {
            for _ in 0..MAX_ANEW_RUNS {
                let Some(case) = self.read(|r| r.case(id, receiver))? else { break };
                let made = match ask(&case) {
                    Err(Fault::Unanswered) => return Ok(concluded),
                    Err(Fault::Unusable) => None,
                    Ok(made) => Some(made).filter(|made| fits(&case.place, made)),
                };
                let kept = match &made {
                    Some(made) => self.write(|w| w.keep(&case, made)),
                    None => self.write(|w| w.count_attempt(&case.conversation)),
                };
                match kept {
                    // read again, also to see that it was deleted
                    Err(Error::Changed(_) | Error::NotFound { .. }) => continue,
                    // longer than a summary may be, or empty
                    Err(Error::Invalid { .. }) => self.write(|w| w.count_attempt(&case.conversation))?,
                    Err(e) => return Err(e),
                    Ok(()) => concluded += usize::from(made.is_some()),
                }
                break;
            }
        }
        Ok(concluded)
    }
}

/// Whether the answer names a place the run could choose, or a new one with a title.
fn fits(place: &Place, made: &Made) -> bool {
    match (place, &made.topic) {
        (Place::Untold, _) | (Place::Fixed { .. }, Some(_)) => true,
        (Place::Open(topics), Some(MadeTopic { id: Some(id), .. })) => topics.iter().any(|t| t.id == *id),
        // a new one is found again by its title
        (Place::Open(_), Some(MadeTopic { id: None, title, .. })) => repair_name(title, MAX_TITLE).is_some(),
        (_, None) => false,
    }
}
