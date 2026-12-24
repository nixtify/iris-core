//! Task lists with sections, items, subtasks and places (`docs/adr/0009`, decision 3). A list for shopping is one of
//! them: its sections are the shops. What the store calls a task is an item here and in the tools, because `task` there
//! means Tasks.org.
//!
//! Functions that change something take an [`Edit`], those that only look a [`Reader`]; none of them begins a step or a
//! transaction, so a caller can put several into one. Run them with [`Workspace::try_edit`] and [`Workspace::try_read`].
//! What the workspace checks itself (names, cycles, references, limits of the schema) is not checked here again. The
//! tags of an item are in [`crate::tags`].
//!
//! [`Edit`]: crate::workspace::Edit
//! [`Reader`]: crate::workspace::Reader
//! [`Workspace::try_edit`]: crate::Workspace::try_edit
//! [`Workspace::try_read`]: crate::Workspace::try_read

mod content;
mod due;
mod import;
pub mod item;
pub mod list;
mod listing;
mod overview;
pub mod place;
mod search;
pub mod section;
mod sort;
mod target;
mod tree;

pub use content::{Content, Due, DueTime};
pub use due::is_overdue;
pub use import::import;
pub use item::Item;
pub use list::List;
pub use listing::{contents, Line, Listing};
pub use overview::{overview, Overview};
pub use place::Place;
pub use search::{hits, hits_tagged, search, tagged};
pub use section::Section;
pub use sort::{Sort, SortBy};
pub use target::{section_of, Target};

#[cfg(test)]
mod tests;
