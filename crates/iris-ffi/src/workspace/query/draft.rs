//! What a waiting draft would change, for the preview: its rows and their counts, and the text of one row when the person
//! opens it. All of it is read from the draft, none of it comes from the model.

use super::super::answer::{failed, Answer};
use iris_store::compare::{Comparison, Line, Place, Side};
use iris_store::steps::{kind, refused_draft};
use iris_store::workspace::{self, Change, Counts, DraftState, Kind, OpenDraft, Table};
use iris_store::Workspace;
use serde_json::{json, Map, Value};

pub(super) fn diff(store: &Workspace, id: &str) -> Answer {
    let (draft, revision) = open(store, id)?;
    let diff = draft.diff().map_err(problem)?;
    let counts: Map<String, Value> = diff.counts.iter().map(|(table, counts)| (kind(*table).to_string(), counted(counts))).collect();
    Ok(json!({"revision": revision, "counts": counts, "rows": diff.rows.iter().map(row).collect::<Vec<_>>(), "done": diff.done.iter().map(row).collect::<Vec<_>>()}))
}

/// Whether a rebuild is being worked out, waits for the person, or there is none.
pub(super) fn state(store: &Workspace) -> Answer {
    Ok(match store.draft().map_err(problem)?.map(|draft| draft.state) {
        Some(DraftState::Building) => json!("building"),
        Some(DraftState::Previewing) => json!("waiting"),
        None => Value::Null,
    })
}

/// The text of a note or the description of an item, before and after. It can take some hundred milliseconds.
pub(super) fn text(store: &Workspace, id: &str, object: &str, row: &str) -> Answer {
    let table = [Table::Note, Table::Task].into_iter().find(|table| kind(*table) == object).ok_or_else(|| json!({"error": "protocol"}))?;
    let (draft, revision) = open(store, id)?;
    Ok(match draft.compare(table, row).map_err(problem)? {
        Comparison::Places(places) => json!({"revision": revision, "places": places.iter().map(place).collect::<Vec<_>>()}),
        Comparison::Whole { old, new } => json!({"revision": revision, "old": old, "new": new}),
    })
}

/// The draft `id` and its revision, so that the screen can tell whether it shows the one it asked about.
fn open(store: &Workspace, id: &str) -> Result<(OpenDraft, i64), Value> {
    let revision = store.draft().map_err(problem)?.filter(|draft| draft.id == id).map(|draft| draft.revision);
    // for one that is gone the store says so itself
    let draft = store.open_draft(id).map_err(problem)?;
    Ok((draft, revision.unwrap_or_default()))
}

fn problem(error: workspace::Error) -> Value {
    match error {
        workspace::Error::Draft(fault) => json!({"error": refused_draft(&fault).code}),
        workspace::Error::NoRow { .. } => json!({"error": "not_found"}),
        error => failed(error),
    }
}

/// Only what is not zero.
fn counted(counts: &Counts) -> Value {
    let Counts { added, removed, merged, changed, moved, unchanged } = *counts;
    let all = [("added", added), ("removed", removed), ("merged", merged), ("changed", changed), ("moved", moved), ("unchanged", unchanged)];
    all.into_iter().filter(|(_, n)| *n > 0).map(|(name, n)| (name.to_string(), json!(n))).collect::<Map<_, _>>().into()
}

fn row(change: &Change) -> Value {
    let kinds = match &change.kind {
        Kind::Added => vec!["added"],
        Kind::Removed => vec!["removed"],
        Kind::Merged { .. } => vec!["merged"],
        // moved first: it is shown once, in its new place
        Kind::Kept { changed, moved } => [("moved", *moved), ("changed", *changed)].into_iter().filter_map(|(name, is)| is.then_some(name)).collect(),
    };
    let mut row = json!({"kinds": kinds, "object": kind(change.table), "id": change.id, "title": change.title, "path": change.path});
    if let Some((table, id)) = &change.parent {
        row["parent"] = json!({"object": kind(*table), "id": id});
    }
    if let Some(from) = &change.from {
        row["from"] = json!(from);
    }
    if let Kind::Merged { into } = &change.kind {
        row["into"] = json!({"object": kind(into.table), "id": into.id, "title": into.name});
    }
    if !change.was.is_empty() || !change.now.is_empty() {
        (row["was"], row["now"]) = (json!(change.was), json!(change.now));
    }
    for (name, tags) in [("tags_given", &change.tags_given), ("tags_taken", &change.tags_taken)] {
        if !tags.is_empty() {
            row[name] = json!(tags);
        }
    }
    if let Some(lines) = change.lines {
        row["text"] = json!(lines);
    }
    if change.loses {
        row["loses"] = json!(true);
    }
    row
}

fn place(place: &Place) -> Value {
    json!({"old_first": place.old_first, "new_first": place.new_first, "lines": place.lines.iter().map(line).collect::<Vec<_>>()})
}

fn line(line: &Line) -> Value {
    let side = match line.side {
        Side::Both => "both",
        Side::Old => "old",
        Side::New => "new",
    };
    json!({"side": side, "pieces": line.pieces.iter().map(|(marked, text)| json!({"text": text, "marked": marked})).collect::<Vec<_>>()})
}
