//! A session on files (`--db <file>`): reminders and timers in the file itself, notes and lists in a workspace beside it.

use crate::Session;
use iris_core::{LangPack, Store};
use iris_store::{moving, SqliteStore, Workspace};
use std::path::Path;
use std::sync::Arc;

impl Session {
    /// Opens the database `file` and its workspace, the directory `<file>.workspace`, and creates what is missing. Notes
    /// and lists that are still in the database move first. The error says what went wrong; there is no session without them.
    pub fn on_files(now_ms: i64, zone: &str, lang: &str, file: &Path) -> Result<Self, String> {
        let dir = moving::workspace_of(file);
        let old = SqliteStore::open(file).map_err(|e| format!("the database {} could not be opened: {e}", file.display()))?;
        let workspace = Workspace::open(&dir).map_err(|e| format!("the workspace {} could not be opened: {e}", dir.display()))?;
        let packs = LangPack::builtin();
        let pack = packs.iter().find(|pack| pack.code == lang).or_else(|| packs.iter().find(|pack| pack.code == "en")).expect("English is built in");
        let word = |key: &str| pack.messages.get(key, &[]);
        let untitled = word("export.untitled");
        moving::notes(&old, &workspace, &word("workspace.inbox"), &untitled)
            .and_then(|_| moving::lists(&old, &workspace, &word("workspace.unnamed_list"), &untitled))
            .map_err(|e| format!("the notes and lists of {} could not all be moved to {}, the others are still where they were: {e}", file.display(), dir.display()))?;
        let store: Arc<dyn Store> = Arc::new(old);
        Ok(Self::over(now_ms, zone, lang, store, workspace))
    }
}
