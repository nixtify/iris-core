//! A session on files (`--db <file>`): the entries in the file itself, the notes in a workspace beside it.

use crate::Session;
use iris_core::{LangPack, Store};
use iris_store::{moving, SqliteStore, Workspace};
use std::path::Path;
use std::sync::Arc;

impl Session {
    /// Opens the database `file` and its workspace, the directory `<file>.workspace`, and creates what is missing. Notes
    /// that are still in the database move first. The error says what went wrong; there is no session without its notes.
    pub fn on_files(now_ms: i64, zone: &str, lang: &str, file: &Path) -> Result<Self, String> {
        let dir = moving::workspace_of(file);
        let old = SqliteStore::open(file).map_err(|e| format!("the database {} could not be opened: {e}", file.display()))?;
        let workspace = Workspace::open(&dir).map_err(|e| format!("the workspace {} could not be opened: {e}", dir.display()))?;
        let packs = LangPack::builtin();
        let pack = packs.iter().find(|pack| pack.code == lang).or_else(|| packs.iter().find(|pack| pack.code == "en")).expect("English is built in");
        let word = |key: &str| pack.messages.get(key, &[]);
        moving::notes(&old, &workspace, &word("workspace.inbox"), &word("export.untitled"))
            .map_err(|e| format!("the notes of {} could not be moved to {}, they are still where they were: {e}", file.display(), dir.display()))?;
        let store: Arc<dyn Store> = Arc::new(old);
        Ok(Self::over(now_ms, zone, lang, store, workspace))
    }
}
