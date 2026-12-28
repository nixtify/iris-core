//! A workspace with a few notes and a model that works in it, for the tests of drafts.

use super::*;
use iris_ffi::{IrisCore, Workspace};
use iris_store::notes::{self, folder, note, Sort};
use iris_store::short::Ids;
use iris_store::workspace::{DraftState, Origin, Table};
use serde_json::{json, Value};
use std::sync::Arc;
use tempfile::TempDir;

pub struct Studio {
    pub core: Arc<IrisCore>,
    pub fake: Fake,
    pub ws: Arc<Workspace>,
    pub dir: TempDir,
}

pub fn open_in(dir: &TempDir, core: &IrisCore) -> Arc<Workspace> {
    let ws = Workspace::over(iris_store::Workspace::open(dir.path()).unwrap().with_clock(|| NOW));
    core.set_workspace(ws.clone());
    core.show_drafts("de".into());
    ws
}

/// The notes "A" to "F" in "Alt", and the empty folder "Neu".
pub fn studio() -> Studio {
    let dir = tempfile::tempdir().unwrap();
    let (core, fake) = setup_with(Vec::new(), true);
    let ws = open_in(&dir, &core);
    let s = Studio { core, fake, ws, dir };
    s.by_hand(|e| {
        let old = folder::create(e, None, "Alt", Sort::default())?;
        folder::create(e, None, "Neu", Sort::default())?;
        ["A", "B", "C", "D", "E", "F"].iter().try_for_each(|title| note::create(e, Some(&old), title, &format!("Das ist {title}.")).map(drop))
    });
    s
}

impl Studio {
    pub fn by_hand(&self, f: impl FnOnce(&mut iris_store::workspace::Edit) -> iris_store::refusal::Result<()>) {
        let store = self.ws.store();
        let step = store.begin_step(Origin::User, None, "").unwrap();
        store.try_edit(&step, f).unwrap();
        store.end_step(&step).unwrap();
    }

    pub fn id(&self, title: &str) -> String {
        let id = |r: &iris_store::workspace::Reader| {
            let note = notes::all(r)?.into_iter().find(|(n, _)| n.title == title).expect("the note is there").0;
            Ok(Ids::of(r, Table::Note)?.short(&note.id).to_string())
        };
        self.ws.store().try_read(id).unwrap()
    }

    /// The titles in the folder, as the user finds them in the app.
    pub fn notes_in(&self, name: &str) -> Vec<String> {
        let found = self.ws.store().try_read(|r| {
            let id = folder::resolve(r, name)?;
            Ok(notes::all(r)?.into_iter().filter(|(n, _)| n.folder_id.as_deref() == Some(&id)).map(|(n, _)| n.title).collect::<Vec<_>>())
        });
        let mut titles = found.unwrap();
        titles.sort();
        titles
    }

    pub fn moves(&self, titles: &[&str]) -> Value {
        let ids: Vec<Value> = titles.iter().map(|title| json!({"id": self.id(title), "folder": "Neu"})).collect();
        calls(&ids.into_iter().map(|args| ("note_move", args)).collect::<Vec<_>>())
    }

    /// Moves the first four notes, which is more than Iris does without asking.
    pub fn rebuilt(&self) -> Value {
        self.fake.replies(vec![self.moves(&["A", "B", "C", "D"]), text("Passt das so?")]);
        say(&self.core, "Räum auf", &[])
    }

    pub fn deleted(&self, title: &str) -> Value {
        self.fake.replies(vec![calls(&[("note_delete", json!({"id": self.id(title)}))]), text("Soll ich?")]);
        say(&self.core, "Lösch das", &[])
    }

    pub fn state(&self) -> Option<DraftState> {
        self.ws.store().draft().unwrap().map(|draft| draft.state)
    }

    /// The model takes the user's words for `decision` about the one open question.
    pub fn answered(&self, words: &str, decision: &str, then: Vec<Value>) -> Value {
        let id = open(&self.core)[0]["id"].clone();
        let mut replies = vec![calls(&[("confirm_decide", json!({"id": id, "decision": decision, "named": "entry.draft"}))])];
        replies.extend(then);
        self.fake.replies(replies);
        say(&self.core, words, &[])
    }

    pub fn undo(&self) -> Value {
        self.fake.replies(vec![calls(&[("entry_undo", json!({}))]), text("Gut.")]);
        say(&self.core, "Rückgängig", &[])["done"][0]["result"].clone()
    }
}
