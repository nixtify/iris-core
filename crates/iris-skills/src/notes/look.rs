//! The tools that only look: the tree of folders, the search and the text of one note.

use super::{facts, folder_at, line, named, Did};
use crate::data::{known, local, with};
use crate::workspace::{count, missing, Access, Outcome};
use iris_core::actions::Args;
use iris_core::Cx;
use iris_store::notes::{self, note, Branch, Extent, Sort};
use iris_store::short::Ids;
use iris_store::workspace::Table;
use serde_json::{json, Value};

/// How many folders and notes one tree has at most, and how many levels when the call does not say.
const LINES: usize = 200;
const DEPTH: usize = 3;
/// How many notes a search shows.
const FOUND: usize = 20;
/// How many lines of a text one call reads. What is still too much for the model is cut on the way to it.
const READ: usize = 400;

pub(super) fn act(store: &Access, action: &str, args: &Args, cx: &Cx) -> Option<Outcome<Did>> {
    let looked = match action {
        "note.tree" => tree(store, args, cx),
        "note.search" => search(store, args, cx),
        "note.read" => read(store, args, cx),
        _ => return None,
    };
    Some(looked.map(Did::looked))
}

/// `{"folder"?, "total", "notes": [...], "folders": [{"path", "total", "notes", "more"?}], "more"?}`: every folder shown
/// is one entry with its path, the upper levels first, so what is cut from the end is the deepest.
fn tree(store: &Access, args: &Args, cx: &Cx) -> Outcome<Value> {
    let extent = Extent { depth: count(args, "depth", DEPTH), lines: LINES, skip: count(args, "skip", 0) };
    store.read(cx, |r| {
        let start = folder_at(r, args, "folder")?;
        let tree = notes::tree(r, start.as_deref(), Sort::default(), extent)?;
        let ids = Ids::of(r, Table::Note)?;
        let mut folders = Vec::new();
        let mut level: Vec<&Branch> = tree.folders.iter().collect();
        while !level.is_empty() {
            folders.extend(level.iter().map(|branch| with(json!({"path": branch.path.join("/")}), content(&ids, branch))));
            level = level.into_iter().flat_map(|branch| &branch.folders).collect();
        }
        let of = start.map(|_| tree.path.join("/"));
        Ok(with(with(known(json!({"folder": of})), content(&ids, &tree)), json!({"folders": (!folders.is_empty()).then_some(folders)})))
    })
}

/// What lies directly in a folder, how many notes it holds at any depth, and how much of that is not shown.
fn content(ids: &Ids, branch: &Branch) -> Value {
    let notes: Vec<Value> = branch.notes.iter().map(|note| line(ids, note)).collect();
    known(json!({"total": branch.total, "notes": (!notes.is_empty()).then_some(notes), "more": (branch.more > 0).then_some(branch.more)}))
}

/// `left_out`: short words of the query that no note has beside the longer ones, so these were found without them.
fn search(store: &Access, args: &Args, cx: &Cx) -> Outcome<Value> {
    let (query, tag) = (args.text("query"), args.text("tag"));
    if query.or(tag).is_none() {
        return Err(missing("query"));
    }
    store.read(cx, |r| {
        let ids = Ids::of(r, Table::Note)?;
        let (shown, total, left_out) = match (query, tag) {
            (Some(query), tag) => {
                let hits = tag.map_or_else(|| notes::hits(r, query), |tag| notes::hits_tagged(r, query, tag))?;
                let shown = hits.first.iter().take(FOUND).map(|hit| {
                    let found: String = hit.found.iter().map(|piece| piece.text.as_str()).collect();
                    Ok(with(facts(r, &ids, &hit.row)?, json!({"found": (!found.is_empty()).then_some(found)})))
                });
                (shown.collect::<iris_store::refusal::Result<Vec<_>>>()?, hits.total, hits.left_out)
            }
            (None, tag) => {
                let tagged = notes::tagged(r, tag.unwrap_or_default())?;
                (tagged.iter().take(FOUND).map(|note| facts(r, &ids, note)).collect::<iris_store::refusal::Result<_>>()?, tagged.len(), Vec::new())
            }
        };
        let more = total - shown.len();
        Ok(known(json!({"notes": shown, "more": (more > 0).then_some(more), "left_out": (!left_out.is_empty()).then_some(left_out)})))
    })
}

/// The text is exactly as stored, so a part of it can be the `old` of `note.edit`.
fn read(store: &Access, args: &Args, cx: &Cx) -> Outcome<Value> {
    let first = count(args, "first", 1);
    let (facts, modified, lines) = store.read(cx, |r| {
        let id = named(r, args, "id")?;
        let (note, _) = notes::get(r, &id)?;
        Ok((facts(r, &Ids::of(r, Table::Note)?, &note)?, note.modified_at, note::read(r, &id, first, READ)?))
    })?;
    let more = lines.total.saturating_sub(first - 1 + READ);
    let place = json!({"modified": local(cx, modified), "lines": lines.total, "first": (first > 1).then_some(first), "more": (more > 0).then_some(more)});
    Ok(with(with(facts, place), json!({"text": lines.text})))
}
