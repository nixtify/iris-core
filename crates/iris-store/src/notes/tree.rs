//! The tree of folders and notes, cut to what fits into one answer.

use super::folder;
use super::listing::{names, Folder, Note, Sort};
use crate::refusal::Result;
use crate::workspace::Reader;
use std::collections::{BTreeMap, VecDeque};

/// How much of a tree is wanted.
#[derive(Debug, Clone, Copy)]
pub struct Extent {
    /// How many levels: 1 is only what lies in the folder itself.
    pub depth: usize,
    /// How many folders and notes at most.
    pub lines: usize,
    /// How many of the folders and notes directly in the folder are passed over, because they were shown before.
    pub skip: usize,
}

/// A folder of the tree with what is shown of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// `None` for the top level.
    pub folder: Option<Folder>,
    /// The names from the top level down, its own included.
    pub path: Vec<String>,
    /// How many notes it holds at any depth.
    pub total: usize,
    pub folders: Vec<Branch>,
    pub notes: Vec<Note>,
    /// How many folders and notes it holds at any depth that are not shown. A folder that is shown counts its own, and
    /// what was passed over ([`Extent::skip`]) is not counted.
    pub more: usize,
}

/// The tree below `folder` (`None` is the top level), sorted as [`names`] does. When there is not room for all, the upper
/// levels come first, so that the tree is there as a whole before any part of it in full.
pub fn tree(r: &Reader, folder: Option<&str>, top_level: Sort, extent: Extent) -> Result<Branch> {
    let sizes = Sizes::of(r)?;
    let start = folder.map(|id| Folder::need(r, id)).transpose()?;
    let above = folder.map_or(Ok(Vec::new()), |id| folder::names_to(r, id))?;
    let mut lines = extent.lines;
    let mut open = VecDeque::from([(None, start, above, 1)]);
    // a branch comes after the one it lies in
    let mut branches: Vec<(Option<usize>, Branch)> = Vec::new();
    while let Some((parent, folder, path, level)) = open.pop_front() {
        let id = folder.as_ref().map(|folder| folder.id.clone());
        let size = sizes.below(id.as_deref());
        let mut branch = Branch { folder, path, total: size.notes, folders: Vec::new(), notes: Vec::new(), more: size.folders + size.notes };
        if level <= extent.depth && lines > 0 && branch.more > 0 {
            let (folders, mut notes) = names(r, id.as_deref(), top_level)?;
            let skip = if parent.is_none() { extent.skip } else { 0 };
            let notes = notes.split_off(skip.saturating_sub(folders.len()).min(notes.len()));
            branch.more = notes.len();
            for folder in folders.into_iter().skip(skip) {
                if lines == 0 {
                    let size = sizes.below(Some(&folder.id));
                    branch.more += 1 + size.folders + size.notes;
                    continue;
                }
                lines -= 1;
                let path = branch.path.iter().chain([&folder.name]).cloned().collect();
                open.push_back((Some(branches.len()), Some(folder), path, level + 1));
            }
            branch.notes = notes.into_iter().take(lines).collect();
            branch.more -= branch.notes.len();
            lines -= branch.notes.len();
        }
        branches.push((parent, branch));
    }
    let mut root = None;
    while let Some((parent, mut branch)) = branches.pop() {
        // they came in from behind
        branch.folders.reverse();
        match parent {
            Some(at) => branches[at].1.folders.push(branch),
            None => root = Some(branch),
        }
    }
    Ok(root.expect("the first branch has no parent"))
}

#[derive(Debug, Clone, Copy, Default)]
struct Size {
    folders: usize,
    notes: usize,
}

/// How much every folder holds at any depth.
struct Sizes(BTreeMap<Option<String>, Size>);

impl Sizes {
    fn of(r: &Reader) -> Result<Self> {
        let parents: BTreeMap<String, Option<String>> = r.rows("SELECT id, parent_id FROM folder", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
        let notes: Vec<(Option<String>, usize)> = r.rows("SELECT folder_id, count(*) FROM note GROUP BY folder_id", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut sizes: BTreeMap<Option<String>, Size> = BTreeMap::new();
        let mut add = |from: Option<String>, folders: usize, notes: usize| {
            let mut at = Some(from);
            // no folder is deeper than there are folders, so a cycle, which an edit may hold until it ends, ends here
            for _ in 0..=parents.len() + 1 {
                let Some(id) = at else { break };
                at = id.as_ref().map(|id| parents.get(id).cloned().flatten());
                let size = sizes.entry(id).or_default();
                size.folders += folders;
                size.notes += notes;
            }
        };
        for parent in parents.values() {
            add(parent.clone(), 1, 0);
        }
        for (folder, count) in notes {
            add(folder, 0, count);
        }
        Ok(Self(sizes))
    }

    fn below(&self, folder: Option<&str>) -> Size {
        self.0.get(&folder.map(String::from)).copied().unwrap_or_default()
    }
}
