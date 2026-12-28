//! What a draft deletes, and what it only merged. A note that went into another one is not lost as long as its words
//! still stand there; the store looks for them, nobody has to be believed.

use super::{changes, standing, Named, OpenDraft};
use crate::text::unix;
use crate::workspace::{journal, DraftFault, Edit, Reader, Result, Row, Table};
use rusqlite::{params, Connection};
use serde_json::Value;
use std::collections::BTreeSet;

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
    /// The notes that went into another one.
    pub(super) fn merged_away(&self) -> Result<BTreeSet<String>> {
        self.read(|r| Ok(r.rows("SELECT note_id FROM merged", [], |r| r.get(0))?.into_iter().collect()))
    }

    /// The rows of the workspace that are gone after a yes. With any, the yes has to name the deletion; without, the
    /// draft only changes things. Not among them are tags taken from something that stays, reminders that go with what
    /// they are about, and merged notes whose title and text, as they were before the step, still stand word for word in
    /// the note they went into. That note is held to the same: it is named, although it stays, when words of its own are
    /// gone. So is a note that had text and has none any more.
    pub fn deletions(&self) -> Result<Vec<Named>> {
        self.read(|r| {
            let mut gone = Vec::new();
            for line in changes::of(r.connection(), &journal::entries(r.connection(), &self.step)?)? {
                let Some(old) = &line.after else { continue };
                // a row that is still there is named only for words it has lost
                if let Some(new) = &line.before {
                    if !(line.table == Table::Note && (emptied(old, new) || took_in(r, &line.id)?)) {
                        continue;
                    }
                }
                let link = matches!(line.table, Table::NoteTag | Table::TaskTag);
                if line.before.is_none() && goes_along(r, line.table, old)? {
                    continue;
                }
                if !link && home(r, line.table, &line.id, old)?.is_none() {
                    let name = match &line.before {
                        Some(_) => line.table.label_of(&r.need(line.table, &line.id)?),
                        None => r.name_of(line.table, old)?,
                    };
                    gone.push(Named { table: line.table, name, id: line.id });
                }
            }
            for one in standing::gone(r, &self.step, &self.standing)? {
                if !gone.contains(&one) {
                    gone.push(one);
                }
            }
            Ok(gone)
        })
    }
}

/// Whether this is a deleted reminder about something that is gone too.
pub(super) fn goes_along(r: &Reader, table: Table, old: &Row) -> Result<bool> {
    table.about(old).map_or(Ok(false), |(to, id)| Ok(r.get(to, id)?.is_none()))
}

/// Whether a note that had text has none any more: that is a loss like a deletion. Of a changed row there may be only
/// the changed columns.
pub(super) fn emptied(old: &Row, new: &Row) -> bool {
    let text = |row: &Row| row.get("body").and_then(Value::as_str).map(|body| !body.trim().is_empty());
    text(old) == Some(true) && text(new) == Some(false)
}

/// Whether another note went into this one.
pub(super) fn took_in(r: &Reader, id: &str) -> Result<bool> {
    Ok(!r.rows("SELECT 1 FROM merged WHERE into_id = ?1 LIMIT 1", [id], |r| r.get::<_, i64>(0))?.is_empty())
}

/// The note that a deleted one went into, or the one that went into, and so on; `None` if its words do not stand there,
/// or if it was not merged. For a note that is still there it is that note itself.
pub(super) fn home(r: &Reader, table: Table, id: &str, old: &Row) -> Result<Option<Named>> {
    if table != Table::Note {
        return Ok(None);
    }
    // a note is deleted once, so the way has an end; UNION keeps it so whatever the table says
    let sql = "WITH RECURSIVE way(id) AS (SELECT ?1 UNION SELECT into_id FROM merged JOIN way ON note_id = way.id)
        SELECT id, title, body FROM note WHERE id IN (SELECT id FROM way)";
    // of a changed row there may be only the changed columns; a title that stayed is no loss
    let text = |column: &str| old.get(column).and_then(Value::as_str).unwrap_or_default();
    // the note it went into has this form of line ends since then
    let (title, body) = (text("title"), unix(text("body")));
    let notes = r.rows(sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let has = |(_, into, text): &(String, String, String)| (stands(into, title) || stands(text, title)) && stands(text, &body);
    Ok(notes.into_iter().find(has).map(|(id, name, _)| Named { table, id, name }))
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
