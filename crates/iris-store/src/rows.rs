//! What notes, lists, reminders and tags share when they write rows.

use crate::refusal::{Refusal, Result};
use crate::workspace::{Edit, Error, Reader, Row, Slot, Table};
use jiff::tz::TimeZone;
use serde_json::Value;

/// The columns of a change.
pub(crate) fn columns<const N: usize>(columns: [(&str, Value); N]) -> Row {
    columns.into_iter().map(|(column, value)| (column.to_string(), value)).collect()
}

/// A row that has to be there; `field` is what the refusal names.
pub(crate) fn known(r: &Reader, table: Table, id: &str, field: &str) -> Result<Row> {
    Ok(r.get(table, id)?.ok_or_else(|| Refusal::not_found(field, id))?)
}

/// A zone under the name the database of zones has for it; a zone it does not know would make the moment unknowable.
/// `field` is what the refusal names.
pub(crate) fn known_zone(name: &str, field: &str) -> Result<String> {
    let zone = TimeZone::get(name).ok();
    Ok(zone.as_ref().and_then(TimeZone::iana_name).ok_or_else(|| Refusal::invalid(field))?.to_string())
}

/// [`Edit::reorder`], telling a missing neighbour from a missing row.
pub(crate) fn reorder_row(e: &mut Edit, table: Table, id: &str, slot: Slot) -> Result<()> {
    match (e.reorder(table, id, slot), slot) {
        (Err(Error::NoRow { id: missing, .. }), Slot::After(after)) if missing == after && after != id => {
            Err(Refusal::not_found("after", after).into())
        }
        (result, _) => Ok(result?),
    }
}
