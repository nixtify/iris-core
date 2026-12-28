//! What a spec says of the notes in the workspace: `= note "Milch" folder=Schule/Mathe` and `= count note 2`.

use iris_store::notes::{self, folder, Note};
use iris_store::Workspace;

/// Every note with its text and the path of its folder, empty at the top level.
pub fn all(ws: &Workspace) -> Vec<(Note, String, String)> {
    let all = ws.try_read(|r| {
        let path = |note: &Note| note.folder_id.as_deref().map_or(Ok(String::new()), |id| folder::path_of(r, id));
        notes::all(r)?.into_iter().map(|(note, text)| path(&note).map(|path| (note, text, path))).collect()
    });
    all.expect("the workspace can be read")
}

/// Checks that a note called `title` is there, in the folder that `rest` may name.
pub(crate) fn check(ws: &Workspace, title: &str, rest: &str) -> Result<(), String> {
    let notes = all(ws);
    let fits = |path: &str| rest.strip_prefix("folder=").is_none_or(|folder| folder == path);
    if notes.iter().any(|(note, _, path)| note.title == title && fits(path)) {
        return Ok(());
    }
    let there: Vec<String> = notes.iter().map(|(note, _, path)| format!("{path}/{}", note.title)).collect();
    Err(format!("no note {title:?} {rest}; there are {there:?}"))
}

pub(crate) fn check_count(ws: &Workspace, n: &str) -> Result<(), String> {
    let have = all(ws).len();
    (have.to_string() == n).then_some(()).ok_or(format!("expected {n} notes, found {have}"))
}
