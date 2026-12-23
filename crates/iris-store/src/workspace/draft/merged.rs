//! What a draft deletes, and what it only merged. A note that went into another one is not lost as long as its words
//! still stand there; the store looks for them, nobody has to be believed.

use super::{changes, Named, OpenDraft};
use crate::text::unix;
use crate::workspace::{journal, DraftFault, Edit, Reader, Result, Row, Table};
use rusqlite::{params, Connection};

/// Only the file of a draft has this table, as it has `outside`: after the yes or the no nobody asks any more.
const TABLE: &str = "CREATE TABLE merged(note_id TEXT NOT NULL PRIMARY KEY, into_id TEXT NOT NULL) STRICT, WITHOUT ROWID";

pub(super) fn create(to: &Connection) -> Result<()> {
    Ok(to.execute_batch(TABLE)?)
}

impl Edit<'_> {
    /// Notes that the text of the note `id`, which is deleted next, went into the note `into`. Only a draft can.
    pub(crate) fn merged(&mut self, id: &str, into: &str) -> Result<()> {
        if !self.in_draft() {
            return Err(DraftFault::Needed.into());
        }
        self.connection().execute("INSERT INTO merged(note_id, into_id) VALUES (?1, ?2)", params![id, into])?;
        Ok(())
    }
}

impl OpenDraft {
    /// The rows of the workspace that are gone after a yes. With any, the yes has to name the deletion; without, the
    /// draft only changes things. Not among them are tags taken from something that stays, and merged notes whose title
    /// and text, as they were before the step, still stand word for word in the note they went into.
    pub fn deletions(&self) -> Result<Vec<Named>> {
        self.read(|r| {
            let mut gone = Vec::new();
            for line in changes::of(r.connection(), &journal::entries(r.connection(), &self.step)?)? {
                let (None, Some(old)) = (&line.before, &line.after) else { continue };
                let link = matches!(line.table, Table::NoteTag | Table::TaskTag);
                if !link && !(line.table == Table::Note && kept(r, &line.id, old)?) {
                    gone.push(Named { table: line.table, name: line.table.label_of(old), id: line.id });
                }
            }
            Ok(gone)
        })
    }
}

/// Whether the words of the deleted note `id` stand in the note it went into, or in the one that went into, and so on.
fn kept(r: &Reader, id: &str, old: &Row) -> Result<bool> {
    // a note is deleted once, so the way has an end; UNION keeps it so whatever the table says
    let sql = "WITH RECURSIVE way(id) AS (SELECT ?1 UNION SELECT into_id FROM merged JOIN way ON note_id = way.id)
        SELECT title, body FROM note WHERE id IN (SELECT id FROM way)";
    let text = |column: &str| old[column].as_str().unwrap_or_default();
    // the note it went into has this form of line ends since then
    let (title, body) = (text("title"), unix(text("body")));
    let notes = r.rows(sql, [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    Ok(notes.iter().any(|(into, text)| (stands(into, title) || stands(text, title)) && stands(text, &body)))
}

/// Whether `words` are in `text`, and not as a part of other words: a note "3" is not kept by "30 Eier". Blanks around
/// them do not matter.
fn stands(text: &str, words: &str) -> bool {
    let words = words.trim();
    let joined = |a: Option<char>, b: Option<char>| a.is_some_and(char::is_alphanumeric) && b.is_some_and(char::is_alphanumeric);
    let mut from = 0;
    while let Some(at) = text[from..].find(words).map(|at| from + at) {
        let end = at + words.len();
        if !joined(text[..at].chars().next_back(), words.chars().next()) && !joined(words.chars().next_back(), text[end..].chars().next()) {
            return true;
        }
        // the next one may begin inside this one
        from = at + text[at..].chars().next().map_or(1, char::len_utf8);
    }
    false
}
