//! Changing rows inside a step.

use super::order::{self, Slot};
use super::write::Writer;
use super::{draft, reminder, Copy, DraftFault, Error, Now, Reader, Result, Row, Table};
use rusqlite::{params, Connection};
use serde_json::Value;
use std::collections::BTreeSet;
use std::ops::Deref;

/// One change of a step (see [`super::Workspace::edit`]). It reads like a [`Reader`].
pub struct Edit<'a> {
    conn: &'a Connection,
    reader: Reader<'a>,
    pub(super) writer: Writer<'a>,
    pub(super) at: Now,
    new_id: &'a dyn Fn() -> String,
    /// Set in a draft.
    copy: Option<Copy>,
    /// See [`super::Workspace::edit_directly`].
    directly: bool,
    /// The reminders it was to change, also those that were like that already.
    pub(super) reminders: BTreeSet<String>,
}

impl<'a> Deref for Edit<'a> {
    type Target = Reader<'a>;

    fn deref(&self) -> &Reader<'a> {
        &self.reader
    }
}

impl<'a> Edit<'a> {
    pub(super) fn new(conn: &'a Connection, step: &'a str, at: Now, new_id: &'a dyn Fn() -> String, copy: Option<Copy>, directly: bool) -> Self {
        let reader = Reader::of(conn, copy.is_some_and(|copy| copy.partial));
        Self { conn, reader, writer: Writer::new(conn, step), at, new_id, copy, directly, reminders: BTreeSet::new() }
    }

    /// The last thing before a commit: what follows from the changes, and whether they fit the rest.
    pub(super) fn finish(mut self) -> Result<()> {
        reminder::follow(&mut self.writer, &self.at, &reminder::Way::Edit)?;
        self.writer.settle()
    }

    /// Adds a row behind its siblings and returns its id. `id`, `created_at` and `modified_at` are filled in when
    /// missing (an import brings its own); columns left out get the schema's default.
    pub fn insert(&mut self, table: Table, row: Row) -> Result<String> {
        if let Some(column) = row.keys().find(|c| !table.has(c) || *c == "position" || table.is_course(c)) {
            return Err(Error::Column { table, column: column.clone() });
        }
        self.add(table, row)
    }

    /// [`Edit::insert`] for a row that may say how far it has come. A reminder that does not is planned.
    pub(super) fn add(&mut self, table: Table, mut row: Row) -> Result<String> {
        if table.has("id") && !row.contains_key("id") {
            row.insert("id".into(), (self.new_id)().into());
        }
        for column in ["created_at", "modified_at"] {
            if table.has(column) && !row.contains_key(column) {
                row.insert(column.into(), self.at.ms.into());
            }
        }
        // STRICT would turn a number into a text, and the journal would look for the row under another id
        if let Some(column) = table.shape().key.iter().find(|c| row.get(**c).and_then(Value::as_str).is_none_or(str::is_empty)) {
            return Err(Error::Invalid { rule: format!("{}.{column}", table.name()) });
        }
        self.require_inside(table, None, &row)?;
        if table == Table::Reminder && !row.contains_key("next_at") {
            reminder::plan(&self.reader, &mut row, &self.at)?;
        }
        let id = table.id_of(&row);
        if self.get(table, &id)?.is_some() {
            return Err(Error::Exists { table, id });
        }
        if table.has("position") {
            let position = self.writer.make_room(table, &row, Slot::Last)?;
            row.insert("position".into(), position.into());
        }
        self.writer.write(table, &id, Some(&row))?;
        Ok(id)
    }

    /// Changes the columns in `changes`. A row that gets other siblings that way (another folder, list, section or
    /// parent) goes behind them; [`Edit::reorder`] puts it elsewhere.
    pub fn update(&mut self, table: Table, id: &str, changes: Row) -> Result<()> {
        let fixed = |c: &str| table.shape().key.contains(&c) || ["position", "created_at", "modified_at"].contains(&c) || table.is_course(c);
        if let Some(column) = changes.keys().find(|c| !table.has(c) || fixed(c)) {
            return Err(Error::Column { table, column: column.clone() });
        }
        self.require_inside(table, Some(id), &changes)?;
        if table == Table::Reminder {
            self.reminders.insert(id.to_string());
        }
        let old = self.need(table, id)?;
        if changes.iter().all(|(c, v)| super::table::same(&old[c], v)) {
            return Ok(());
        }
        let mut row = old.clone();
        row.extend(changes);
        row.insert("modified_at".into(), self.at.ms.into());
        if table == Table::Reminder && row.iter().any(|(c, v)| reminder::says_when(c) && !super::table::same(&old[c], v)) {
            reminder::plan(&self.reader, &mut row, &self.at)?;
        }
        if !order::same_group(table, &old, &row) {
            let position = self.writer.make_room(table, &row, Slot::Last)?;
            row.insert("position".into(), position.into());
        }
        self.writer.write(table, id, Some(&row))
    }

    /// Puts a row at another place among its siblings. That is no change of its content: `modified_at` stays.
    pub fn reorder(&mut self, table: Table, id: &str, slot: Slot) -> Result<()> {
        if !table.has("position") {
            return Err(Error::Column { table, column: "position".into() });
        }
        self.require_inside(table, Some(id), &Row::new())?;
        if let Slot::After(sibling) = slot {
            // an error of its own when the draft of a part does not have it
            self.get(table, sibling)?;
        }
        let row = self.need(table, id)?;
        if slot == Slot::After(id) || order::is_at(&self.reader, table, &row, slot)? {
            return Ok(());
        }
        let position = self.writer.make_room(table, &row, slot)?;
        let row = Row::from_iter([("position".to_string(), position.into())]);
        self.writer.write(table, id, Some(&row))
    }

    /// Deletes a row together with its tag links and the reminders about it. Any other row that points at it (a note in the
    /// folder, an item of the list) refuses the deletion; the caller deletes those first.
    pub fn delete(&mut self, table: Table, id: &str) -> Result<()> {
        self.require_inside(table, Some(id), &Row::new())?;
        self.need(table, id)?;
        for link in table.shape().links {
            for (column, _) in link.shape().references.iter().filter(|(_, to)| *to == table) {
                for link_id in self.ids_where(*link, column, id)? {
                    self.writer.write(*link, &link_id, None)?;
                }
            }
        }
        self.writer.write(table, id, None)
    }

    /// Notes a small fact about the workspace itself, such as the id of the folder for offline notes. It is not part of
    /// the person's data: undo leaves it alone, so whoever reads an id here checks that the row still exists. A draft
    /// refuses it, because nothing would bring it back into the workspace.
    pub fn set_meta(&mut self, key: &str, value: &str) -> Result<()> {
        if self.copy.is_some() {
            return Err(DraftFault::Meta.into());
        }
        self.conn.execute("INSERT INTO meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", params![key, value])?;
        Ok(())
    }

    /// In a draft of a part, refuses to change a row outside it, and to put anything under a note or an item outside.
    /// Things may move into a folder, a list or a section outside.
    pub(super) fn require_inside(&self, table: Table, id: Option<&str>, columns: &Row) -> Result<()> {
        if !self.copy.is_some_and(|copy| copy.partial) {
            return Ok(());
        }
        let under = table.shape().references.iter().filter(|(_, to)| matches!(to, Table::Note | Table::Task));
        let under = under.filter_map(|(column, to)| Some((*to, columns.get(*column)?.as_str()?)));
        for (table, id) in under.chain(id.map(|id| (table, id))) {
            if draft::is_outside(self.conn, table, id)? {
                return Err(DraftFault::Scope.into());
            }
        }
        Ok(())
    }

    pub(super) fn in_draft(&self) -> bool {
        self.copy.is_some()
    }

    /// For a change so large that the person should see it first: refuses it when it is made directly.
    pub(crate) fn require_preview(&self) -> Result<()> {
        if self.directly { Err(DraftFault::Needed.into()) } else { Ok(()) }
    }

    /// The time of this change, in epoch milliseconds.
    pub fn now(&self) -> i64 {
        self.at.ms
    }
}
