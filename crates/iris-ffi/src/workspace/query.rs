//! What the screens read.

mod list;

use super::answer::{refused, request, Answer};
use iris_store::notes::{self, folder, Folder, Note, Sort, SortBy};
use iris_store::search::Piece;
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
    Notes {},
    Note { id: String },
    Search { text: String },
    Lists { here: Here },
    List { id: String, here: Here },
    SearchItems { text: String, here: Here },
    About {},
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
    let query = request(json)?;
    store.try_read(|r| read(r, query)).map_err(refused)
}

fn read(r: &Reader, query: Query) -> refusal::Result<Value> {
    Ok(match query {
        Query::Folder { id, sort, desc } => {
            let listing = notes::contents(r, id.as_deref(), Sort { by: sort.by(), desc })?;
            let folders: Vec<Value> = listing.folders.iter().map(|line| with(folder_json(&line.folder), "notes", json!(line.notes))).collect();
            let lines: Vec<Value> = listing.notes.iter().map(|line| with(note_json(&line.note), "preview", json!(line.preview))).collect();
            json!({"path": path(r, id.as_deref())?, "folders": folders, "notes": lines})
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
            json!({"hits": shown, "total": hits.total})
        }
        Query::Lists { here } => list::overview(r, here.read()?)?,
        Query::List { id, here } => list::one(r, &id, here.read()?)?,
        Query::SearchItems { text, here } => list::search(r, &text, here.read()?)?,
        Query::About {} => json!({"inbox": notes::known_inbox(r)?, "sqlite": iris_store::sqlite_version()}),
    })
}

fn pieces(pieces: &[Piece]) -> Vec<Value> {
    pieces.iter().map(|p| json!({"text": p.text, "hit": p.hit})).collect()
}

fn path(r: &Reader, folder: Option<&str>) -> refusal::Result<Vec<String>> {
    folder.map_or(Ok(Vec::new()), |id| folder::names_to(r, id))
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
