//! Making one note out of several.

use super::note;
use crate::refusal::{Refusal, Result};
use crate::rows::{columns, known};
use crate::tags::{self, Owner};
use crate::workspace::{Edit, Table};

/// Puts the notes `ids` at the end of the note `into`, in this order, and deletes them. Each comes with its title as a
/// heading and its whole text, nothing is shortened or changed; `into` also gets their tags and reminders, which keep
/// the name they had. Only in a draft (`draft_needed`), which remembers what went where and so knows that nothing was
/// lost.
///
/// All or none: a refusal names the note by its number, counted from 0 (`ids[2]`).
pub fn merge(e: &mut Edit, ids: &[&str], into: &str) -> Result<()> {
    known(e, Table::Note, into, "into")?;
    if ids.is_empty() {
        return Err(Refusal::invalid("ids").into());
    }
    for (n, id) in ids.iter().enumerate() {
        let field = format!("ids[{n}]");
        if *id == into || ids[..n].contains(id) {
            return Err(Refusal::invalid(&field).into());
        }
        let row = known(e, Table::Note, id, &field)?;
        let text = |column: &str| row[column].as_str().unwrap_or_default();
        note::append_part(e, into, &part(text("title"), text("body")))?;
        for tag in tags::of(e, Owner::Note, id)? {
            tags::add(e, Owner::Note, into, &tag.name)?;
        }
        for (reminder, own) in e.rows("SELECT id, title FROM reminder WHERE note_id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))? {
            let title = own.unwrap_or_else(|| text("title").to_string());
            e.update(Table::Reminder, &reminder, columns([("note_id", into.into()), ("title", title.into())]))?;
        }
        e.merged(id, into)?;
        note::delete(e, id)?;
    }
    Ok(())
}

/// A note as a part of another. A text that begins with the title, like one that got its title from its first line, needs
/// no heading above that.
fn part(title: &str, body: &str) -> String {
    let first = body.lines().map(|line| line.trim_start_matches('#').trim()).find(|line| !line.is_empty());
    match first {
        Some(first) if first == title => body.to_string(),
        Some(_) => format!("## {title}\n\n{body}"),
        None => format!("## {title}"),
    }
}
