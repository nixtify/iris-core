//! Reading rows.

use super::{draft, journal, DraftFault, Error, Problem, Reason, Result, Row, Table};
use rusqlite::types::{ToSql, ToSqlOutput, ValueRef};
use rusqlite::{params_from_iter, Connection, OptionalExtension, Params};
use serde_json::Value;

/// Reads the workspace, inside a change also what that change has done so far.
pub struct Reader<'a> {
    conn: &'a Connection,
    /// This is a draft of a part (see [`super::Scope`]).
    partial: bool,
}

impl<'a> Reader<'a> {
    pub(super) fn new(conn: &'a Connection) -> Self {
        Self::of(conn, false)
    }

    pub(super) fn of(conn: &'a Connection, partial: bool) -> Self {
        Self { conn, partial }
    }

    pub(super) fn connection(&self) -> &'a Connection {
        self.conn
    }

    pub(super) fn partial(&self) -> bool {
        self.partial
    }

    /// The rows of a query, a SELECT with or without WITH. Anything else is refused, because it would go past the
    /// journal: SQLite's own `readonly` lets COMMIT, ATTACH and most PRAGMAs pass, and a PRAGMA may already act while it
    /// is prepared, so the first word is checked before that.
    pub fn rows<T>(&self, sql: &str, params: impl Params, map: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        let refused = || Error::NotARead(sql.to_string());
        let first = sql.trim_start().split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or_default();
        if !["SELECT", "WITH"].iter().any(|word| first.eq_ignore_ascii_case(word)) {
            return Err(refused());
        }
        let mut stmt = self.conn.prepare_cached(sql)?;
        if !stmt.readonly() {
            return Err(refused());
        }
        let rows = stmt.query_map(params, map)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// In a draft of a part, a row that only the workspace has is an error and not `None`.
    pub fn get(&self, table: Table, id: &str) -> Result<Option<Row>> {
        let shape = table.shape();
        let sql = format!("SELECT {} FROM {} WHERE {}", shape.columns.join(", "), shape.name, table.where_key());
        let image = |r: &rusqlite::Row| {
            shape.columns.iter().enumerate().map(|(i, c)| Ok((c.to_string(), from_sql(r.get_ref(i)?)?))).collect()
        };
        let row = self.conn.prepare_cached(&sql)?.query_row(params_from_iter(table.key_of(id)?), image).optional()?;
        if row.is_none() && self.partial && draft::is_outside(self.conn, table, id)? {
            return Err(DraftFault::Scope.into());
        }
        Ok(row)
    }

    /// Like [`Reader::get`], but a row that is not there is an error.
    pub fn need(&self, table: Table, id: &str) -> Result<Row> {
        self.get(table, id)?.ok_or_else(|| Error::NoRow { table, id: id.to_string() })
    }

    /// The ids of the rows of `table` whose `column` is `value`.
    pub(super) fn ids_where(&self, table: Table, column: &str, value: &str) -> Result<Vec<String>> {
        let shape = table.shape();
        let sql = format!("SELECT {} FROM {} WHERE {column} = ?1", shape.key.join(", "), shape.name);
        self.rows(&sql, [value], |r| {
            let key = shape.key.iter().enumerate().map(|(i, c)| Ok((c.to_string(), Value::String(r.get(i)?))));
            Ok(table.id_of(&key.collect::<rusqlite::Result<Row>>()?))
        })
    }

    /// A small fact about the workspace itself (see [`super::Edit::set_meta`]).
    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self.rows("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))?.pop())
    }

    /// What a person knows a row by. A reminder without a title is called like what it is about, also when that is gone.
    pub(super) fn name_of(&self, table: Table, row: &Row) -> Result<String> {
        let own = table.label_of(row);
        let Some((to, id)) = table.about(row).filter(|_| own.is_empty()) else { return Ok(own) };
        match self.get(to, id)? {
            Some(target) => Ok(to.label_of(&target)),
            None => Ok(journal::last_name(self.conn, to, id)?.unwrap_or_default()),
        }
    }

    /// `reason` about a row, with the name it has now.
    pub(super) fn problem(&self, table: Table, id: &str, reason: Reason) -> Result<Problem> {
        let name = self.get(table, id)?.map(|row| self.name_of(table, &row)).transpose()?.unwrap_or_default();
        Ok(Problem { table, id: id.to_string(), name, reason })
    }
}

fn from_sql(value: ValueRef) -> rusqlite::Result<Value> {
    Ok(match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => i.into(),
        ValueRef::Real(f) => f.into(),
        ValueRef::Text(_) => value.as_str()?.into(),
        // the tables are STRICT and have no BLOB column
        ValueRef::Blob(_) => return Err(rusqlite::types::FromSqlError::InvalidType.into()),
    })
}

/// A JSON value as a statement's parameter.
pub(super) struct Param<'a>(pub &'a Value);

impl ToSql for Param<'_> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(match self.0 {
            Value::Null => ToSqlOutput::Borrowed(ValueRef::Null),
            Value::Bool(b) => i64::from(*b).into(),
            Value::Number(n) => match (n.as_i64(), n.as_f64()) {
                (Some(i), _) => i.into(),
                (None, Some(f)) => f.into(),
                (None, None) => return Err(rusqlite::Error::ToSqlConversionFailure("number out of range".into())),
            },
            Value::String(s) => ToSqlOutput::Borrowed(ValueRef::Text(s.as_bytes())),
            Value::Array(_) | Value::Object(_) => return Err(rusqlite::Error::ToSqlConversionFailure("not a column value".into())),
        })
    }
}
