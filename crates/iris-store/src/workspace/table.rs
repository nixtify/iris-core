//! The data tables as the journal sees them: which columns make up a row, what it points at, where names are unique.
//! A test compares this with the schema, so the two cannot drift apart.

use super::{Error, Result};
use serde_json::{Map, Value};

/// A row, or some of its columns: column name to value.
pub type Row = Map<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Table {
    Folder,
    Note,
    Tag,
    NoteTag,
    List,
    Section,
    Place,
    Task,
    TaskTag,
    Reminder,
}

/// What the store needs to know about a table.
pub(super) struct Shape {
    pub name: &'static str,
    /// The primary key; two columns for the links between a row and its tags.
    pub key: &'static [&'static str],
    /// Every column of a row's image, key included.
    pub columns: &'static [&'static str],
    /// The column a person knows the row by.
    pub label: Option<&'static str>,
    pub references: &'static [(&'static str, Table)],
    /// Names are unique among the rows that agree in these columns.
    pub unique_within: Option<&'static [&'static str]>,
    /// What goes with a row when it is deleted: its tag links, and the reminders about it.
    pub links: &'static [Table],
}

static FOLDER: Shape = Shape {
    name: "folder",
    key: &["id"],
    columns: &["id", "parent_id", "name", "position", "sort", "sort_desc", "created_at", "modified_at"],
    label: Some("name"),
    references: &[("parent_id", Table::Folder)],
    unique_within: Some(&["parent_id"]),
    links: &[],
};
static NOTE: Shape = Shape {
    name: "note",
    key: &["id"],
    columns: &["id", "folder_id", "title", "body", "pinned", "position", "created_at", "modified_at"],
    label: Some("title"),
    references: &[("folder_id", Table::Folder)],
    unique_within: None,
    links: &[Table::NoteTag, Table::Reminder],
};
static TAG: Shape = Shape {
    name: "tag",
    key: &["id"],
    columns: &["id", "name", "color", "created_at", "modified_at"],
    label: Some("name"),
    references: &[],
    unique_within: Some(&[]),
    links: &[Table::NoteTag, Table::TaskTag],
};
static NOTE_TAG: Shape = Shape {
    name: "note_tag",
    key: &["note_id", "tag_id"],
    columns: &["note_id", "tag_id"],
    label: None,
    references: &[("note_id", Table::Note), ("tag_id", Table::Tag)],
    unique_within: None,
    links: &[],
};
static LIST: Shape = Shape {
    name: "list",
    key: &["id"],
    columns: &["id", "name", "color", "position", "sort", "sort_desc", "created_at", "modified_at"],
    label: Some("name"),
    references: &[],
    unique_within: Some(&[]),
    links: &[Table::Reminder],
};
static SECTION: Shape = Shape {
    name: "section",
    key: &["id"],
    columns: &["id", "list_id", "name", "position", "created_at", "modified_at"],
    label: Some("name"),
    references: &[("list_id", Table::List)],
    unique_within: Some(&["list_id"]),
    links: &[],
};
static PLACE: Shape = Shape {
    name: "place",
    key: &["id"],
    columns: &["id", "name", "address", "lat", "lon", "created_at", "modified_at"],
    label: Some("name"),
    references: &[],
    unique_within: None,
    links: &[],
};
static TASK: Shape = Shape {
    name: "task",
    key: &["id"],
    columns: &[
        "id", "list_id", "section_id", "parent_id", "title", "description", "due_date", "due_time", "due_zone", "priority",
        "place_id", "completed_at", "position", "quantity", "unit", "remark", "created_at", "modified_at",
    ],
    label: Some("title"),
    references: &[("list_id", Table::List), ("section_id", Table::Section), ("parent_id", Table::Task), ("place_id", Table::Place)],
    unique_within: None,
    links: &[Table::TaskTag, Table::Reminder],
};
static TASK_TAG: Shape = Shape {
    name: "task_tag",
    key: &["task_id", "tag_id"],
    columns: &["task_id", "tag_id"],
    label: None,
    references: &[("task_id", Table::Task), ("tag_id", Table::Tag)],
    unique_within: None,
    links: &[],
};
static REMINDER: Shape = Shape {
    name: "reminder",
    key: &["id"],
    columns: &[
        "id", "title", "task_id", "list_id", "note_id", "date", "time", "zone", "offset_min", "repeat", "state", "next_at",
        "snoozed_until", "created_at", "modified_at",
    ],
    label: Some("title"),
    references: &[("task_id", Table::Task), ("list_id", Table::List), ("note_id", Table::Note)],
    unique_within: None,
    links: &[],
};

impl Table {
    pub const ALL: [Table; 10] = [
        Table::Folder,
        Table::Note,
        Table::Tag,
        Table::NoteTag,
        Table::List,
        Table::Section,
        Table::Place,
        Table::Task,
        Table::TaskTag,
        Table::Reminder,
    ];

    pub(super) fn shape(self) -> &'static Shape {
        match self {
            Table::Folder => &FOLDER,
            Table::Note => &NOTE,
            Table::Tag => &TAG,
            Table::NoteTag => &NOTE_TAG,
            Table::List => &LIST,
            Table::Section => &SECTION,
            Table::Place => &PLACE,
            Table::Task => &TASK,
            Table::TaskTag => &TASK_TAG,
            Table::Reminder => &REMINDER,
        }
    }

    pub fn name(self) -> &'static str {
        self.shape().name
    }

    pub(super) fn from_name(name: &str) -> Option<Table> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// The tables that point at this one, with the column that does.
    pub(super) fn referrers(self) -> impl Iterator<Item = (Table, &'static str)> {
        Self::ALL.into_iter().flat_map(move |from| {
            from.shape().references.iter().filter(move |(_, to)| *to == self).map(move |(column, _)| (from, *column))
        })
    }

    pub(super) fn has(self, column: &str) -> bool {
        self.shape().columns.contains(&column)
    }

    /// Whether the column says how far a reminder has come. Only the store writes that, also when nobody touches the
    /// reminder, so it never counts as a change.
    pub(super) fn is_course(self, column: &str) -> bool {
        self == Table::Reminder && ["state", "next_at", "snoozed_until"].contains(&column)
    }

    /// What a reminder is about, by the columns of `row`; `None` for one that stands alone, and for other tables.
    pub(super) fn about(self, row: &Row) -> Option<(Table, &str)> {
        let references = self.shape().references.iter().filter(|_| self == Table::Reminder);
        references.filter_map(|(column, to)| Some((*to, row.get(*column)?.as_str()?))).next()
    }

    /// The values of the key columns for a row's id.
    pub(super) fn key_of(self, id: &str) -> Result<Vec<String>> {
        if self.shape().key.len() == 1 {
            return Ok(vec![id.to_string()]);
        }
        let parts: Vec<String> = serde_json::from_str(id)?;
        if parts.len() != self.shape().key.len() {
            return Err(Error::NoRow { table: self, id: id.to_string() });
        }
        Ok(parts)
    }

    /// The id of a row from its key columns.
    pub(super) fn id_of(self, row: &Row) -> String {
        let text = |column: &&str| row.get(*column).and_then(Value::as_str).unwrap_or_default();
        match self.shape().key {
            [a, b] => link(text(a), text(b)),
            key => text(&key[0]).to_string(),
        }
    }

    /// `key = ?1`, or both key columns; the parameters are [`Table::key_of`].
    pub(super) fn where_key(self) -> String {
        let terms: Vec<String> = self.shape().key.iter().enumerate().map(|(i, k)| format!("{k} = ?{}", i + 1)).collect();
        terms.join(" AND ")
    }

    pub(super) fn label_of(self, row: &Row) -> String {
        self.shape().label.and_then(|c| row.get(c)).and_then(Value::as_str).unwrap_or_default().to_string()
    }
}

/// The id of a [`Table::NoteTag`] or [`Table::TaskTag`] row, which has no id column of its own. JSON, because an
/// imported id may contain any character.
pub fn link(owner: &str, tag: &str) -> String {
    serde_json::json!([owner, tag]).to_string()
}

/// Equal as stored: SQLite keeps 15 as 15.0 in a REAL column, and a flag may be given as `true`.
pub(super) fn same(a: &Value, b: &Value) -> bool {
    let number = |v: &Value| match v {
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        v => v.as_f64(),
    };
    match (a.as_i64(), b.as_i64()) {
        (Some(a), Some(b)) => a == b,
        _ => match (number(a), number(b)) {
            (Some(a), Some(b)) => a == b,
            _ => a == b,
        },
    }
}
