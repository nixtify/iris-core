//! Why notes, lists and reminders say no, in terms of the request: a code and the field it is about. The workspace speaks
//! of rows and rules of the schema; this translates, so that a tool can tell the model what to correct.

use crate::text::NameFault;
use crate::workspace::{self, Edit, Problem, Reader, Reason, Table, Workspace};
use std::collections::BTreeMap;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The request does not fit. Nothing was changed.
    #[error("refused: {0:?}")]
    Refused(Refusal),
    /// The store failed, or was used wrongly. Correcting the request would not help.
    #[error(transparent)]
    Store(workspace::Error),
}

/// `field` is the column a value was meant for, or the function's parameter where there is no such column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// `value` is what was looked for, empty when it is only known where.
    NotFound { field: String, value: String },
    /// The value fits several places, and one was meant.
    Ambiguous { field: String, count: usize },
    /// A sibling is called `name`, upper and lower case aside.
    NameTaken { field: String, name: String },
    /// `name` would lie inside itself.
    Cycle { field: String, name: String },
    /// `name` cannot go because of these rows in it, counted by table.
    NotEmpty { field: String, name: String, content: BTreeMap<Table, usize> },
    /// The text has a line, number `at` counted from 1, that is too long to be sent whole.
    LongLine { field: String, at: usize },
    /// The item `name` has no time it is due, and a reminder was to count from that.
    NoDueTime { field: String, name: String },
    /// The time is over.
    Past { field: String },
    /// The value breaks a rule. For a name, `fault` may say which.
    Invalid { field: String, fault: Option<NameFault> },
}

impl Refusal {
    /// The code a tool reports.
    pub fn code(&self) -> &'static str {
        match self {
            Refusal::NotFound { .. } => "not_found",
            Refusal::Ambiguous { .. } => "ambiguous",
            Refusal::NameTaken { .. } => "name_taken",
            Refusal::Cycle { .. } => "cycle",
            Refusal::NotEmpty { .. } => "not_empty",
            Refusal::LongLine { .. } => "long_line",
            Refusal::NoDueTime { .. } => "no_due_time",
            Refusal::Past { .. } => "past",
            Refusal::Invalid { .. } => "invalid",
        }
    }

    pub fn field(&self) -> &str {
        match self {
            Refusal::NotFound { field, .. }
            | Refusal::Ambiguous { field, .. }
            | Refusal::NameTaken { field, .. }
            | Refusal::Cycle { field, .. }
            | Refusal::NotEmpty { field, .. }
            | Refusal::LongLine { field, .. }
            | Refusal::NoDueTime { field, .. }
            | Refusal::Past { field }
            | Refusal::Invalid { field, .. } => field,
        }
    }

    pub(crate) fn not_found(field: &str, value: &str) -> Self {
        Refusal::NotFound { field: field.into(), value: value.into() }
    }

    pub(crate) fn invalid(field: &str) -> Self {
        Refusal::Invalid { field: field.into(), fault: None }
    }

    /// For what [`crate::text::clean_name`] refuses.
    pub(crate) fn name(field: &str, fault: NameFault) -> Self {
        Refusal::Invalid { field: field.into(), fault: Some(fault) }
    }

    /// The same refusal about one of several: `items[14]` makes the field `unit` to `items[14].unit`.
    pub fn within(self, place: &str) -> Self {
        let field = format!("{place}.{}", self.field());
        self.at(&field)
    }

    /// The same refusal about another field.
    pub fn at(mut self, place: &str) -> Self {
        match &mut self {
            Refusal::NotFound { field, .. }
            | Refusal::Ambiguous { field, .. }
            | Refusal::NameTaken { field, .. }
            | Refusal::Cycle { field, .. }
            | Refusal::NotEmpty { field, .. }
            | Refusal::LongLine { field, .. }
            | Refusal::NoDueTime { field, .. }
            | Refusal::Past { field }
            | Refusal::Invalid { field, .. } => *field = place.to_string(),
        }
        self
    }

    /// The first problem speaks for all of them; `None` when it is not about a request (undo).
    fn from_problems(problems: &[Problem]) -> Option<Self> {
        let first = problems.first()?;
        let name = first.name.clone();
        Some(match &first.reason {
            Reason::Missing { column } => Refusal::not_found(column, ""),
            Reason::NameTaken => Refusal::NameTaken { field: "name".into(), name },
            Reason::Cycle => Refusal::Cycle { field: "parent_id".into(), name },
            Reason::OtherList { column } => Refusal::invalid(column),
            Reason::NoDueTime => Refusal::NoDueTime { field: "offset_min".into(), name },
            Reason::UsedBy { .. } => {
                let mut content = BTreeMap::new();
                for problem in problems.iter().filter(|p| (p.table, &p.id) == (first.table, &first.id)) {
                    if let Reason::UsedBy { table, .. } = problem.reason {
                        *content.entry(table).or_default() += 1;
                    }
                }
                Refusal::NotEmpty { field: "id".into(), name, content }
            }
            Reason::Changed | Reason::Breaks { .. } => return None,
        })
    }
}

/// The column a rule is about. The workspace says `note.folder_id` for a wrong reference and a missing value, and the
/// name of the CHECK, `note_title`, for a rule of the schema.
fn field_of(rule: &str) -> &str {
    if let Some((_, column)) = rule.split_once('.') {
        return column;
    }
    Table::ALL.iter().find_map(|table| rule.strip_prefix(table.name())?.strip_prefix('_')).unwrap_or(rule)
}

impl From<Refusal> for Error {
    fn from(refusal: Refusal) -> Self {
        Error::Refused(refusal)
    }
}

impl From<workspace::Error> for Error {
    fn from(e: workspace::Error) -> Self {
        let refusal = match &e {
            workspace::Error::Invalid { rule } => Some(Refusal::invalid(field_of(rule))),
            workspace::Error::NoRow { id, .. } => Some(Refusal::not_found("id", id)),
            workspace::Error::Exists { .. } => Some(Refusal::invalid("id")),
            workspace::Error::Refused(problems) => Refusal::from_problems(problems),
            _ => None,
        };
        refusal.map_or(Error::Store(e), Error::Refused)
    }
}

impl Workspace {
    /// [`Workspace::edit`] for functions that refuse with a [`Refusal`], which rolls back like any error. What the
    /// workspace itself refuses, at the latest when `f` is done, comes out as one too.
    pub fn try_edit<T>(&self, step: &str, f: impl FnOnce(&mut Edit) -> Result<T>) -> Result<T> {
        carry(|aside| self.edit(step, |e| f(e).map_err(aside)))
    }

    /// [`Workspace::edit_directly`] for functions that refuse with a [`Refusal`].
    pub fn try_edit_directly<T>(&self, step: &str, f: impl FnOnce(&mut Edit) -> Result<T>) -> Result<T> {
        carry(|aside| self.edit_directly(step, |e| f(e).map_err(aside)))
    }

    /// [`Workspace::edit_at_once`] for functions that refuse with a [`Refusal`].
    pub fn try_edit_at_once<T>(&self, step: &str, mut f: impl FnMut(&mut Edit) -> Result<T>) -> Result<T> {
        carry(|aside| self.edit_at_once(step, |e| f(e).map_err(&mut *aside)))
    }

    /// [`Workspace::read`] for functions that refuse with a [`Refusal`].
    pub fn try_read<T>(&self, f: impl FnOnce(&Reader) -> Result<T>) -> Result<T> {
        carry(|aside| self.read(|r| f(r).map_err(aside)))
    }
}

/// Brings a refusal through a call that only knows the workspace's own errors: it waits aside, and any error in its
/// place makes the workspace roll back.
fn carry<T>(call: impl FnOnce(&mut dyn FnMut(Error) -> workspace::Error) -> workspace::Result<T>) -> Result<T> {
    let mut refusal = None;
    let result = call(&mut |e| match e {
        Error::Store(e) => e,
        Error::Refused(r) => {
            refusal = Some(r);
            workspace::Error::Refused(Vec::new())
        }
    });
    result.map_err(|e| refusal.map_or_else(|| e.into(), Error::Refused))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{Origin, Row};
    use serde_json::json;

    fn invalid(rule: &str) -> Error {
        workspace::Error::Invalid { rule: rule.into() }.into()
    }

    fn refusal<T: std::fmt::Debug>(result: Result<T>) -> Refusal {
        match result {
            Err(Error::Refused(refusal)) => refusal,
            other => panic!("not refused: {other:?}"),
        }
    }

    #[test]
    fn both_forms_of_a_rule_name_the_field() {
        for (rule, field) in [
            ("note.folder_id", "folder_id"),
            ("note.id", "id"),
            ("note_title", "title"),
            ("folder_sort_desc", "sort_desc"),
            ("note_tag.tag_id", "tag_id"),
            ("task_due_date", "due_date"),
            ("position", "position"),
        ] {
            assert_eq!(refusal::<()>(Err(invalid(rule))), Refusal::invalid(field), "{rule}");
        }
    }

    /// A CHECK whose name does not follow `<table>_<column>` would reach the model as a field that does not exist.
    #[test]
    fn every_rule_of_the_schema_names_a_column() {
        let ws = Workspace::in_memory().unwrap();
        let checks: Vec<(String, String)> = ws
            .read(|r| r.rows("SELECT name, sql FROM sqlite_schema WHERE type = 'table' AND sql LIKE '%CONSTRAINT%'", [], |r| Ok((r.get(0)?, r.get(1)?))))
            .unwrap();
        let mut seen = 0;
        for (table, sql) in checks.iter().filter(|(t, _)| Table::ALL.iter().any(|known| known.name() == t)) {
            let columns: Vec<String> = ws.read(|r| r.rows("SELECT name FROM pragma_table_info(?1)", [table], |r| r.get(0))).unwrap();
            for rule in sql.split("CONSTRAINT ").skip(1).filter_map(|rest| rest.split_whitespace().next()) {
                seen += 1;
                // latitude and longitude only make sense together
                assert!(rule == "place_coordinates" || columns.iter().any(|c| c == field_of(rule)), "{rule}");
            }
        }
        assert!(seen > 15, "{seen}");
    }

    #[test]
    fn what_the_workspace_refuses_comes_with_code_and_field() {
        let ws = Workspace::in_memory().unwrap();
        let step = ws.begin_step(Origin::Agent, None, "").unwrap();
        let folder = |id: &str, parent: Option<&str>, name: &str| -> Row {
            [("id", json!(id)), ("parent_id", json!(parent)), ("name", json!(name))].map(|(k, v)| (k.to_string(), v)).into_iter().collect()
        };
        let insert = |row: Row| ws.try_edit(&step, |e| Ok(e.insert(Table::Folder, row)?));
        insert(folder("a", None, "Schule")).unwrap();
        insert(folder("b", Some("a"), "Mathe")).unwrap();
        insert(folder("c", Some("a"), "Physik")).unwrap();
        let cycle = ws.try_edit(&step, |e| Ok(e.update(Table::Folder, "a", Row::from_iter([("parent_id".to_string(), json!("b"))]))?));
        let used = ws.try_edit(&step, |e| Ok(e.delete(Table::Folder, "a")?));
        for (refused, code, field) in [
            (refusal(insert(folder("d", None, "SCHULE"))), "name_taken", "name"),
            (refusal(insert(folder("d", Some("weg"), "x"))), "not_found", "parent_id"),
            (refusal(insert(folder("a", None, "x"))), "invalid", "id"),
            (refusal(insert(folder("d", None, "a/b"))), "invalid", "name"),
            (refusal(cycle), "cycle", "parent_id"),
            (refusal(ws.try_edit(&step, |e| Ok(e.delete(Table::Note, "weg")?))), "not_found", "id"),
        ] {
            assert_eq!((refused.code(), refused.field()), (code, field), "{refused:?}");
        }
        let content = BTreeMap::from([(Table::Folder, 2)]);
        assert_eq!(refusal(used), Refusal::NotEmpty { field: "id".into(), name: "Schule".into(), content });
    }

    #[test]
    fn a_refusal_rolls_back_and_a_failure_stays_one() {
        let ws = Workspace::in_memory().unwrap();
        let step = ws.begin_step(Origin::Agent, None, "").unwrap();
        let refused = ws.try_edit(&step, |e| {
            e.insert(Table::Folder, Row::from_iter([("name".to_string(), json!("Schule"))]))?;
            Err::<(), _>(Refusal::Ambiguous { field: "passage".into(), count: 2 }.into())
        });
        assert_eq!(refusal(refused), Refusal::Ambiguous { field: "passage".into(), count: 2 });
        assert!(!ws.end_step(&step).unwrap(), "something was kept");
        let closed = ws.try_edit(&step, |_| Ok(()));
        assert!(matches!(closed, Err(Error::Store(workspace::Error::NoStep(_)))), "{closed:?}");
        assert_eq!(refusal(ws.try_read(|_| Err::<(), _>(Refusal::invalid("query").into()))), Refusal::invalid("query"));
    }
}
