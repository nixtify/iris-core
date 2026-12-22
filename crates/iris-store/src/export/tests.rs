//! What the tests share: a workspace with a clock they set, short ways to fill it, and the export as a map.

mod lists;
mod markdown;
mod notes;
mod random;

use super::*;
use crate::lists::{item, list, section, Content, Target};
use crate::notes::{folder, note, Sort};
use crate::workspace::{Edit, Origin, Row, Table};
use crate::Workspace;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

/// 2027-01-15T08:00:00Z.
const START: i64 = 1_800_000_000_000;

const WORDS: Words = Words { notes: "Notizen", lists: "Listen", untitled: "Unbenannt", decimal: "," };

struct Fixture {
    ws: Workspace,
    now: Arc<AtomicI64>,
}

fn fixture() -> Fixture {
    let now = Arc::new(AtomicI64::new(START));
    let clock = now.clone();
    Fixture { ws: Workspace::in_memory().unwrap().with_clock(move || clock.load(Ordering::Relaxed)), now }
}

impl Fixture {
    /// One change as a step of its own, a second after the one before.
    fn change<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> T {
        self.now.fetch_add(1_000, Ordering::Relaxed);
        let step = self.ws.begin_step(Origin::User, None, "").unwrap();
        let out = self.ws.try_edit(&step, f).unwrap();
        self.ws.end_step(&step).unwrap();
        out
    }

    fn folder(&self, parent: Option<&str>, name: &str) -> String {
        self.change(|e| folder::create(e, parent, name, Sort::default()))
    }

    fn note(&self, folder: Option<&str>, title: &str, body: &str) -> String {
        self.change(|e| note::create(e, folder, title, body))
    }

    /// Writes a row past the functions that clean what they get, as an older or a broken version may have left it.
    fn raw(&self, table: Table, row: Value) -> String {
        let Value::Object(row) = row else { panic!("not a row") };
        self.change(|e| Ok(e.insert(table, Row::from_iter(row))?))
    }

    fn files(&self) -> Vec<File> {
        self.files_with(&WORDS, &TimeZone::UTC)
    }

    fn files_with(&self, words: &Words, zone: &TimeZone) -> Vec<File> {
        self.ws.try_read(|r| export(r, words, zone)).unwrap()
    }

    fn paths(&self) -> Vec<String> {
        self.files().into_iter().map(|file| file.path).collect()
    }

    fn content(&self, path: &str) -> String {
        let files = self.files();
        let found = files.iter().find(|file| file.path == path);
        found.unwrap_or_else(|| panic!("no {path} in {:?}", files.iter().map(|f| &f.path).collect::<Vec<_>>())).content.clone()
    }

    fn toml(&self, path: &str) -> toml::Table {
        self.content(path).parse().unwrap()
    }
}

#[test]
fn an_empty_workspace_is_marked_as_an_export() {
    let f = fixture();
    assert_eq!(f.files(), [File { path: ".iris.toml".into(), content: "version = 1\nnotes = \"Notizen\"\nlists = \"Listen\"\n".into() }]);
}

#[test]
fn the_root_knows_its_directories_and_every_tag() {
    let f = fixture();
    let id = f.note(None, "Plan", "");
    f.change(|e| {
        tags::add(e, tags::Owner::Note, &id, "Garten")?;
        tags::create(e, "\"Zu\" \\ tun", "teal")
    });
    let root = f.toml(".iris.toml");
    let tag = |n: usize| (root["tags"][n]["name"].as_str().unwrap(), root["tags"][n]["color"].as_str().unwrap());
    // also one that nothing carries: the person gave it a colour
    assert_eq!((tag(0), tag(1)), (("\"Zu\" \\ tun", "teal"), ("Garten", "")));
    assert_eq!(root["tags"].as_array().unwrap().len(), 2);
}

#[test]
fn the_words_for_the_directories_are_names_like_any_other() {
    let f = fixture();
    f.note(None, "Plan", "");
    f.change(|e| list::create(e, "Einkauf", "", crate::lists::Sort::default()));
    for (notes, lists, expected) in [
        ("Notes", "Lists", ["Lists/Einkauf.md", "Notes/Plan.md"]),
        ("../a", "A/b", ["A_b/Einkauf.md", "__a/Plan.md"]),
        ("Iris", "iris", ["Iris/Plan.md", "iris (2)/Einkauf.md"]),
    ] {
        let files = f.files_with(&Words { notes, lists, ..WORDS }, &TimeZone::UTC);
        assert_eq!(files[1..].iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), expected);
        let root: toml::Table = files[0].content.parse().unwrap();
        assert!(files.iter().any(|file| file.path == format!("{}/Plan.md", root["notes"].as_str().unwrap())));
        assert!(files.iter().any(|file| file.path == format!("{}/Einkauf.md", root["lists"].as_str().unwrap())));
    }
}
