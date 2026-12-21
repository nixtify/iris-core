//! The one place that writes data tables. It checks references, writes, and journals what it did, all inside the
//! caller's transaction.

use super::read::Param;
use super::table::same;
use super::{check, order, Error, Reader, Reason, Result, Row, Slot, Table};
use rusqlite::{params, params_from_iter, Connection};
use serde_json::Value;
use std::collections::BTreeSet;

/// What a write belongs to.
pub(super) enum Cause<'a> {
    /// A step, which journals it.
    Step(&'a str),
    /// Taking a step back. That is not journaled: the step's own journal says what was taken back, and there is no redo.
    Undo,
}

/// The writes of one transaction.
pub(super) struct Writer<'a> {
    conn: &'a Connection,
    cause: Cause<'a>,
    touched: BTreeSet<(Table, String)>,
}

impl<'a> Writer<'a> {
    pub fn new(conn: &'a Connection, cause: Cause<'a>) -> Self {
        Self { conn, cause, touched: BTreeSet::new() }
    }

    pub fn reader(&self) -> Reader<'a> {
        Reader::new(self.conn)
    }

    /// Brings the row `id` to `target`: inserts it, changes the columns of `target` that differ, or deletes it (`None`).
    /// `moved` says that this changes the row's place in the manual order, not only the number that stands for it.
    pub fn write(&mut self, table: Table, id: &str, target: Option<&Row>, moved: bool) -> Result<()> {
        let reader = self.reader();
        let before = reader.get(table, id)?;
        // where it stood has to be read before the write
        let old_prev = match &before {
            Some(row) if moved => order::previous(&reader, table, row)?,
            _ => None,
        };
        let written = match (&before, target) {
            (None, None) => false,
            (None, Some(row)) => self.insert(table, row)?,
            (Some(old), Some(row)) => self.update(table, id, old, row)?,
            (Some(_), None) => self.delete(table, id)?,
        };
        if !written {
            return Ok(());
        }
        self.touched.insert((table, id.to_string()));
        let Cause::Step(step) = self.cause else { return Ok(()) };
        // the row as SQLite stored it, defaults and conversions included: undo compares with this
        let after = reader.get(table, id)?;
        let json = |row: &Option<Row>| row.as_ref().map(serde_json::to_string).transpose();
        self.conn
            .prepare_cached(
                "INSERT INTO journal(step_id, seq, table_name, row_id, before, after, moved, old_prev)
                 VALUES (?1, (SELECT coalesce(max(seq), 0) + 1 FROM journal WHERE step_id = ?1), ?2, ?3, ?4, ?5, ?6, ?7)",
            )?
            .execute(params![step, table.name(), id, json(&before)?, json(&after)?, moved, old_prev])?;
        Ok(())
    }

    fn insert(&self, table: Table, row: &Row) -> Result<bool> {
        self.require_targets(table, row, |_| true)?;
        let columns: Vec<&str> = row.keys().map(String::as_str).collect();
        let marks = vec!["?"; columns.len()].join(", ");
        let sql = format!("INSERT INTO {}({}) VALUES ({marks})", table.name(), columns.join(", "));
        self.conn.prepare_cached(&sql)?.execute(params_from_iter(row.values().map(Param)))?;
        Ok(true)
    }

    /// Only the columns that differ go into the SET, so a move does not rebuild the search index of a long note.
    fn update(&self, table: Table, id: &str, old: &Row, row: &Row) -> Result<bool> {
        let changed: Vec<(&String, &Value)> = row.iter().filter(|(c, v)| !old.get(*c).is_some_and(|o| same(o, v))).collect();
        if changed.is_empty() {
            return Ok(false);
        }
        self.require_targets(table, row, |column| changed.iter().any(|(c, _)| *c == column))?;
        let key = table.key_of(id)?;
        let sets: Vec<String> = changed.iter().enumerate().map(|(i, (c, _))| format!("{c} = ?{}", key.len() + i + 1)).collect();
        let sql = format!("UPDATE {} SET {} WHERE {}", table.name(), sets.join(", "), table.where_key());
        let key: Vec<Value> = key.into_iter().map(Value::String).collect();
        let params = key.iter().chain(changed.iter().map(|(_, v)| *v)).map(Param);
        self.conn.prepare_cached(&sql)?.execute(params_from_iter(params))?;
        Ok(true)
    }

    /// Looks for rows that still point here first, so the refusal can name them; the schema's RESTRICT would only
    /// say that there are some.
    fn delete(&self, table: Table, id: &str) -> Result<bool> {
        let reader = self.reader();
        let mut problems = Vec::new();
        for (from, column) in table.referrers() {
            for user in reader.ids_where(from, column, id)? {
                problems.push(reader.problem(table, id, Reason::UsedBy { table: from, id: user })?);
            }
        }
        if !problems.is_empty() {
            return Err(Error::Refused(problems));
        }
        let sql = format!("DELETE FROM {} WHERE {}", table.name(), table.where_key());
        self.conn.prepare_cached(&sql)?.execute(params_from_iter(table.key_of(id)?))?;
        Ok(true)
    }

    /// Refuses a row that points at one that does not exist.
    fn require_targets(&self, table: Table, row: &Row, concerns: impl Fn(&str) -> bool) -> Result<()> {
        let mut problems = Vec::new();
        for (column, target) in table.shape().references {
            let id = match row.get(*column) {
                Some(Value::String(id)) if concerns(column) => id,
                Some(Value::String(_) | Value::Null) | None => continue,
                Some(_) => return Err(Error::Invalid { rule: format!("{}.{column}", table.name()) }),
            };
            if self.reader().get(*target, id)?.is_none() {
                let reason = Reason::Missing { column };
                problems.push(super::Problem { table, id: table.id_of(row), name: table.label_of(row), reason });
            }
        }
        if problems.is_empty() { Ok(()) } else { Err(Error::Refused(problems)) }
    }

    /// The position that puts `row` into `slot` among its siblings, renumbering them when no gap is left there.
    pub fn make_room(&mut self, table: Table, row: &Row, slot: Slot) -> Result<i64> {
        let reader = self.reader();
        if let Some(position) = order::position_at(&reader, table, row, slot)? {
            return Ok(position);
        }
        for (n, mut sibling) in (1..).zip(order::everyone(&reader, table, row)?) {
            sibling.insert("position".into(), Value::from(n * order::GAP));
            self.write(table, &table.id_of(&sibling), Some(&sibling), false)?;
        }
        order::position_at(&reader, table, row, slot)?.ok_or(Error::Invalid { rule: "position".into() })
    }

    /// Checks the rows that were written against the rest of the workspace. The last thing before a commit.
    pub fn settle(self) -> Result<()> {
        let problems = check::problems(&self.reader(), &self.touched)?;
        if problems.is_empty() { Ok(()) } else { Err(Error::Refused(problems)) }
    }
}
