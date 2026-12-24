//! The rules between rows that the schema cannot express: unique names, trees without a cycle, one list per task,
//! a due time where a reminder counts from it.
//! They hold for the result of a change, not for every moment in it, so two rows can swap names in one edit.

use super::read::Param;
use super::{reminder, Problem, Reader, Reason, Result, Row, Table};
use crate::text::fold_name;
use rusqlite::params_from_iter;
use serde_json::Value;
use std::collections::BTreeSet;

/// What is wrong with the rows in `touched`, or with others because of them.
pub(super) fn problems(reader: &Reader, touched: &BTreeSet<(Table, String)>) -> Result<Vec<Problem>> {
    let mut found = Vec::new();
    for (table, id) in touched {
        let Some(row) = reader.get(*table, id)? else { continue };
        if name_taken(reader, *table, id, &row)? {
            found.push(reader.problem(*table, id, Reason::NameTaken)?);
        }
        if matches!(table, Table::Folder | Table::Task) && in_itself(reader, *table, id)? {
            found.push(reader.problem(*table, id, Reason::Cycle)?);
        }
        for (task, column) in in_other_list(reader, *table, id)? {
            let problem = reader.problem(Table::Task, &task, Reason::OtherList { column })?;
            // a task and its parent may both have been touched
            if !found.contains(&problem) {
                found.push(problem);
            }
        }
        for id in reminder::without_due(reader, *table, id)? {
            let problem = reader.problem(Table::Reminder, &id, Reason::NoDueTime)?;
            if !found.contains(&problem) {
                found.push(problem);
            }
        }
    }
    Ok(found)
}

/// Compared in Rust, because SQLite folds the case of ASCII letters only.
fn name_taken(reader: &Reader, table: Table, id: &str, row: &Row) -> Result<bool> {
    let Some(scope) = table.shape().unique_within else { return Ok(false) };
    let own = Value::from(id);
    let mut params = vec![&own];
    let mut sql = format!("SELECT name FROM {} WHERE id <> ?1", table.name());
    for column in scope {
        params.push(row.get(*column).unwrap_or(&Value::Null));
        sql += &format!(" AND {column} IS ?{}", params.len());
    }
    let others = reader.rows(&sql, params_from_iter(params.into_iter().map(Param)), |r| r.get::<_, String>(0))?;
    let name = fold_name(&table.label_of(row));
    Ok(others.iter().any(|other| fold_name(other) == name))
}

/// Whether the row is among its own ancestors. UNION drops ancestors seen before, so a cycle ends the walk.
fn in_itself(reader: &Reader, table: Table, id: &str) -> Result<bool> {
    let name = table.name();
    let sql = format!(
        "WITH RECURSIVE up(id) AS (
             SELECT parent_id FROM {name} WHERE id = ?1
             UNION SELECT {name}.parent_id FROM {name} JOIN up ON {name}.id = up.id)
         SELECT 1 FROM up WHERE id = ?1"
    );
    Ok(!reader.rows(&sql, [id], |_| Ok(()))?.is_empty())
}

/// Tasks whose section or parent is in another list, as far as the row `id` is involved.
fn in_other_list(reader: &Reader, table: Table, id: &str) -> Result<Vec<(String, &'static str)>> {
    const BY_SECTION: &str = "SELECT task.id FROM task JOIN section ON section.id = task.section_id AND section.list_id <> task.list_id WHERE";
    const BY_PARENT: &str = "SELECT task.id FROM task JOIN task up ON up.id = task.parent_id AND up.list_id <> task.list_id WHERE";
    let queries = match table {
        Table::Section => vec![(format!("{BY_SECTION} section.id = ?1"), "section_id")],
        Table::Task => vec![
            (format!("{BY_SECTION} task.id = ?1"), "section_id"),
            (format!("{BY_PARENT} task.id = ?1"), "parent_id"),
            (format!("{BY_PARENT} up.id = ?1"), "parent_id"),
        ],
        _ => vec![],
    };
    let mut found = Vec::new();
    for (sql, column) in queries {
        found.extend(reader.rows(&sql, [id], |r| Ok((r.get(0)?, column)))?);
    }
    Ok(found)
}
