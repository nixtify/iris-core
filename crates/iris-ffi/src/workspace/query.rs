//! What the screens read.

mod draft;
mod list;

use super::answer::{refused, request, Answer};
use iris_store::notes::{self, folder, Folder, Note, Sort, SortBy};
use iris_store::search::Piece;
use iris_store::tags;
use iris_store::workspace::Reader;
use iris_store::refusal::Refusal;
use iris_store::{lists, refusal, Workspace};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "get", rename_all = "snake_case", deny_unknown_fields)]
enum Query {
    Folder {
        #[serde(deserialize_with = "Option::deserialize")]
        id: Option<String>,
        #[serde(default)]
        sort: Order,
        #[serde(default)]
        desc: bool,
    },
    Folders {
        #[serde(default)]
        sort: Order,
        #[serde(default)]
        desc: bool,
    },
    Notes {},
    Note { id: String },
    Search { text: String },
    Tags { notes: Vec<String> },
    Lists { here: Here },
    List { id: String, here: Here },
    SearchItems { text: String, here: Here },
    About {},
    Draft { draft: String },
    DraftText { draft: String, object: String, id: String },
}

/// When and where the person is: what is overdue depends on it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Here {
    now: i64,
    zone: String,
}

impl Here {
    fn read(&self) -> refusal::Result<(Timestamp, TimeZone)> {
        let invalid = |field: &str| Refusal::Invalid { field: field.into(), fault: None };
        let now = Timestamp::from_millisecond(self.now).map_err(|_| invalid("now"))?;
        Ok((now, TimeZone::get(&self.zone).map_err(|_| invalid("zone"))?))
    }
}

/// [`lists::SortBy`] by its name.
#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(super) enum ListOrder {
    #[default]
    Manual,
    Due,
    Priority,
    Title,
    Created,
}

impl ListOrder {
    pub fn by(self) -> lists::SortBy {
        match self {
            ListOrder::Manual => lists::SortBy::Manual,
            ListOrder::Due => lists::SortBy::Due,
            ListOrder::Priority => lists::SortBy::Priority,
            ListOrder::Title => lists::SortBy::Title,
            ListOrder::Created => lists::SortBy::Created,
        }
    }
}

/// [`SortBy`] by its name.
#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(super) enum Order {
    #[default]
    Manual,
    Name,
    Created,
    Modified,
}

impl Order {
    pub fn by(self) -> SortBy {
        match self {
            Order::Manual => SortBy::Manual,
            Order::Name => SortBy::Name,
            Order::Created => SortBy::Created,
            Order::Modified => SortBy::Modified,
        }
    }
}

pub(super) fn run(store: &Workspace, json: &str) -> Answer {
    match request(json)? {
        // a draft has a file of its own
        Query::Draft { draft } => draft::diff(store, &draft),
        Query::DraftText { draft, object, id } => draft::text(store, &draft, &object, &id),
        query @ Query::About {} => {
            let mut about = store.try_read(|r| read(r, query)).map_err(refused)?;
            about["draft"] = draft::state(store)?;
            Ok(about)
        }
        query => store.try_read(|r| read(r, query)).map_err(refused),
    }
}

fn read(r: &Reader, query: Query) -> refusal::Result<Value> {
    Ok(match query {
        Query::Folder { id, sort, desc } => {
            let listing = notes::contents(r, id.as_deref(), Sort { by: sort.by(), desc })?;
            let folders: Vec<Value> = listing.folders.iter().map(|line| with(folder_json(&line.folder), "notes", json!(line.notes))).collect();
            let lines: Vec<Value> = listing.notes.iter().map(|line| with(note_json(&line.note), "preview", json!(line.preview))).collect();
            let sort = id.as_deref().map_or(Ok(Sort { by: sort.by(), desc }), |id| notes::sort_of(r, id))?;
            json!({"path": path(r, id.as_deref())?, "sort": sort.by.name(), "desc": sort.desc, "folders": folders, "notes": lines})
        }
        Query::Folders { sort, desc } => {
            let all: Vec<Value> = notes::folders(r, Sort { by: sort.by(), desc })?.iter().map(|(folder, depth)| json!({"id": folder.id, "name": folder.name, "depth": depth})).collect();
            json!({"folders": all})
        }
        Query::Notes {} => {
            let all: Vec<Value> = notes::all(r)?.iter().map(|(note, body)| with(note_json(note), "body", json!(body))).collect();
            json!({"notes": all})
        }
        Query::Note { id } => {
            let (note, body) = notes::get(r, &id)?;
            json!({"path": path(r, note.folder_id.as_deref())?, "note": with(note_json(&note), "body", json!(body))})
        }
        Query::Search { text } => {
            let hits = notes::hits(r, &text)?;
            let shown: Vec<Value> = hits.first.iter().map(|hit| json!({"note": note_json(&hit.row), "path": hit.path, "title": pieces(&hit.title), "found": pieces(&hit.found)})).collect();
            json!({"hits": shown, "total": hits.total, "left_out": hits.left_out})
        }
        Query::Tags { notes } => {
            let used: Vec<Value> = tags::usage_among(r, &notes)?.iter().map(|(tag, notes)| json!({"name": tag.name, "color": tag.color, "notes": notes})).collect();
            json!({"tags": used})
        }
        Query::Lists { here } => list::overview(r, here.read()?)?,
        Query::List { id, here } => list::one(r, &id, here.read()?)?,
        Query::SearchItems { text, here } => list::search(r, &text, here.read()?)?,
        Query::About {} => json!({"inbox": notes::known_inbox(r)?, "sqlite": iris_store::sqlite_version()}),
        Query::Draft { .. } | Query::DraftText { .. } => unreachable!("answered from the draft"),
    })
}

fn pieces(pieces: &[Piece]) -> Vec<Value> {
    pieces.iter().map(|p| json!({"text": p.text, "hit": p.hit})).collect()
}

fn path(r: &Reader, folder: Option<&str>) -> refusal::Result<Vec<Value>> {
    let way = folder.map_or(Ok(Vec::new()), |id| folder::way_to(r, id))?;
    Ok(way.iter().map(|(id, name)| json!({"id": id, "name": name})).collect())
}

fn with(mut object: Value, key: &str, value: Value) -> Value {
    object[key] = value;
    object
}

fn folder_json(folder: &Folder) -> Value {
    json!({
        "id": folder.id, "parent_id": folder.parent_id, "name": folder.name, "sort": folder.sort.by.name(), "desc": folder.sort.desc,
        "created_at": folder.created_at, "modified_at": folder.modified_at,
    })
}

fn note_json(note: &Note) -> Value {
    json!({
        "id": note.id, "folder_id": note.folder_id, "title": note.title, "pinned": note.pinned, "tags": note.tags,
        "created_at": note.created_at, "modified_at": note.modified_at,
    })
}
