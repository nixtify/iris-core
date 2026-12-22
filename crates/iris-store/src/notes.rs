//! Notes in a tree of folders (`docs/adr/0009`, decision 2). Functions that change something take an [`Edit`], those
//! that only look a [`Reader`]; none of them begins a step or a transaction, so a caller can put several into one. Run
//! them with [`Workspace::try_edit`] and [`Workspace::try_read`].
//!
//! Tags are given and taken with [`crate::tags`], for [`crate::tags::Owner::Note`].
//!
//! What the workspace checks itself (names among siblings, cycles, references, lengths) is not checked here again.
//!
//! [`Reader`]: crate::workspace::Reader
//! [`Workspace::try_edit`]: crate::Workspace::try_edit
//! [`Workspace::try_read`]: crate::Workspace::try_read

pub mod folder;
mod import;
mod listing;
pub mod note;
mod search;

pub use import::{import, inbox, title_of};
pub use listing::{contents, Folder, Listing, Note, Sort, SortBy};
pub use search::{search, tagged};

use crate::refusal::{Refusal, Result};
use crate::workspace::{Edit, Error, Row, Slot, Table};
use serde_json::Value;

/// The columns of a change.
fn columns<const N: usize>(columns: [(&str, Value); N]) -> Row {
    columns.into_iter().map(|(column, value)| (column.to_string(), value)).collect()
}

/// [`Edit::reorder`], telling a missing neighbour from a missing row.
fn reorder_row(e: &mut Edit, table: Table, id: &str, slot: Slot) -> Result<()> {
    match (e.reorder(table, id, slot), slot) {
        (Err(Error::NoRow { id: missing, .. }), Slot::After(after)) if missing == after && after != id => {
            Err(Refusal::not_found("after", after).into())
        }
        (result, _) => Ok(result?),
    }
}

#[cfg(test)]
mod tests;
