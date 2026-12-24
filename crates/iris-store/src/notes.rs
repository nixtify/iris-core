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
mod inline;
mod listing;
mod merge;
pub mod note;
mod preview;
mod search;
mod tree;

pub use import::{import, inbox, known_inbox, title_of};
pub use listing::{all, contents, folders, get, names, sort_of, Folder, FolderLine, Listing, Note, NoteLine, Sort, SortBy};
pub use merge::merge;
pub use preview::preview;
pub use search::{hits, hits_tagged, search, tagged};
pub use tree::{tree, Branch, Extent};

#[cfg(test)]
mod tests;
