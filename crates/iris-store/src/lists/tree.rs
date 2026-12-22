//! Items below items, to any depth. No item is deeper than there are items; without that limit a cycle, which an edit
//! may hold until it ends, would keep these going forever.

use crate::refusal::Result;
use crate::workspace::Reader;

/// The subtasks of an item and theirs, a parent always before its children.
pub(super) fn below(r: &Reader, id: &str) -> Result<Vec<String>> {
    let sql = "WITH RECURSIVE below(id, depth) AS (
            SELECT id, 1 FROM task WHERE parent_id = ?1
            UNION ALL SELECT task.id, depth + 1 FROM task JOIN below ON task.parent_id = below.id
            WHERE depth < (SELECT count(*) FROM task))
        SELECT id FROM below ORDER BY depth";
    Ok(r.rows(sql, [id], |r| r.get(0))?)
}

/// The item itself, its parent and so on up to the top.
pub(super) fn upwards(r: &Reader, id: &str) -> Result<Vec<String>> {
    let sql = "WITH RECURSIVE up(id, parent_id, height) AS (
            SELECT id, parent_id, 0 FROM task WHERE id = ?1
            UNION ALL SELECT task.id, task.parent_id, height + 1 FROM task JOIN up ON task.id = up.parent_id
            WHERE height < (SELECT count(*) FROM task))
        SELECT id FROM up ORDER BY height";
    Ok(r.rows(sql, [id], |r| r.get(0))?)
}
