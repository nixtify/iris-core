//! What the tests share: a history on a file with a clock they set, short ways to say something, and the bytes on the disk.

mod after;
mod crash;
mod file;
mod forget;
mod lookup;
mod messages;
mod paging;
mod pause;
mod taken;
mod told;
mod topics;
mod traces;

use super::*;
use rusqlite::Connection;
use serde_json::json;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use tempfile::TempDir;

const START: i64 = 1_800_000_000_000;

/// A history in a directory of its own, which goes when the test ends.
struct Fixture {
    history: History,
    now: Arc<AtomicI64>,
    dir: TempDir,
}

impl std::ops::Deref for Fixture {
    type Target = History;

    fn deref(&self) -> &History {
        &self.history
    }
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let now = Arc::new(AtomicI64::new(START));
    let history = open(&dir, &now);
    Fixture { history, now, dir }
}

fn open(dir: &TempDir, now: &Arc<AtomicI64>) -> History {
    let now = now.clone();
    History::open(dir.path()).unwrap().with_clock(move || now.load(Ordering::Relaxed))
}

impl Fixture {
    fn pass(&self, ms: i64) {
        self.now.fetch_add(ms, Ordering::Relaxed);
    }

    /// A second connection, to look at the file from outside.
    fn raw(&self) -> Connection {
        Connection::open(self.dir.path().join(FILE)).unwrap()
    }

    fn begin(&self) -> String {
        self.write(|w| w.begin()).unwrap().id
    }

    /// The person says something in this conversation.
    fn say(&self, conversation: &str, text: &str) -> Message {
        self.write(|w| w.add(conversation, &Content::person(text))).unwrap()
    }

    /// A conversation about `text` that has ended and was filed and summed up.
    fn concluded(&self, text: &str, topic: &str) -> String {
        let id = self.begin();
        self.say(&id, text);
        self.pass(1);
        self.write(|w| {
            w.end()?;
            conclude(w, &id, topic)
        })
        .unwrap();
        id
    }

    /// A conversation with this provider that has ended: the person says `text`, and the model answers.
    fn talked(&self, receiver: &str, text: &str) -> String {
        let id = self.write(|w| {
            let id = w.begin()?.id;
            let asked = w.add(&id, &Content::person(text))?.place;
            w.send_to(&id, receiver)?;
            w.add(&id, &Content { answers: Some(asked), ..Content::model(format!("Zu {text}"), false) })?;
            w.end()?;
            Ok(id)
        });
        self.pass(1);
        id.unwrap()
    }

    fn conversation(&self, id: &str) -> Conversation {
        self.read(|r| r.conversation(id)).unwrap()
    }

    fn topic(&self, id: &str) -> Topic {
        self.read(|r| r.topic(id)).unwrap()
    }

    fn new_topic(&self) -> String {
        self.write(|w| w.new_topic()).unwrap()
    }

    /// The texts the chat shows, oldest first.
    fn texts(&self, scope: Scope) -> Vec<String> {
        let page = self.read(|r| r.page(scope, false, None, usize::MAX)).unwrap();
        assert_eq!(page.earlier, None);
        page.messages.into_iter().map(|m| m.content.text).collect()
    }

    /// The numbers of the messages the search index finds.
    fn found(&self, term: &str) -> Vec<i64> {
        let raw = self.raw();
        let mut stmt = raw.prepare("SELECT rowid FROM message_fts WHERE message_fts MATCH ?1 ORDER BY rowid").unwrap();
        let rows = stmt.query_map([format!("\"{term}\"")], |r| r.get(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    /// Everything on the disk, the write-ahead log included.
    fn bytes(&self) -> Vec<u8> {
        let file = |name: &str| std::fs::read(self.dir.path().join(name)).unwrap_or_default();
        [file(FILE), file("history.db-wal")].concat()
    }

    fn on_disk(&self, text: &str) -> bool {
        self.bytes().windows(text.len()).any(|w| w == text.as_bytes())
    }
}

/// What the run after a conversation does: every text it writes says what it is about.
fn conclude(w: &mut Writer, conversation: &str, topic: &str) -> Result<()> {
    let seen = w.conversation(conversation)?;
    let (summary, title, about) = (format!("Kurz: {conversation}"), format!("Titel {topic}"), format!("Thema: {topic}"));
    w.conclude(&seen, &Digest { summary: &summary, topic: Some(TopicDigest { id: topic, title: &title, summary: &about }) })
}

/// SQLite's own checks: the file, the references, and the search index against the texts.
fn assert_sound(raw: &Connection) {
    let file: String = raw.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(file, "ok");
    assert!(!raw.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    // rank 1 also compares the index with the content table
    raw.execute("INSERT INTO message_fts(message_fts, rank) VALUES ('integrity-check', 1)", []).unwrap();
}

fn invalid<T: std::fmt::Debug>(result: Result<T>, rule: &str) {
    assert!(matches!(&result, Err(Error::Invalid { rule: r }) if r == rule), "{rule}: {result:?}");
}

fn missing<T: std::fmt::Debug>(result: Result<T>, table: Table) {
    assert!(matches!(&result, Err(Error::NotFound { table: t, .. }) if *t == table), "{table:?}: {result:?}");
}
