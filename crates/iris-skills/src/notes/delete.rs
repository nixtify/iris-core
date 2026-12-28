//! Deleting a note or a folder. The user is asked first, about what the store holds then, and the yes is held to that:
//! when the note or the folder is no longer as the question said, nothing is deleted and the model has to ask anew. In a
//! draft there is no question before it, because the one about the draft names what it deletes.

use super::{folder_at, named, path, place, Did};
use crate::data::known;
use crate::workspace::{Access, No, Outcome};
use iris_core::actions::Args;
use iris_core::steps::Preview;
use iris_core::{Cx, Target};
use iris_store::notes::{self, folder, note, Branch, Extent, Sort};
use iris_store::refusal::{Refusal, Result};
use iris_store::workspace::{Reader, Table};
use serde_json::{json, Value};
use std::hash::{DefaultHasher, Hash, Hasher};

/// What is to be deleted, as the question tells of it.
struct Doomed {
    id: String,
    /// Stands for everything the question was about.
    state: String,
    /// What the message calls it.
    name: String,
    facts: Value,
    /// This is the inbox: only what it holds goes. Notes without a folder make a new one of the same name, and undoing the
    /// deletion of the old one would find the name taken.
    stays: bool,
}

pub(super) fn resolve(store: &Access, action: &str, args: &Args, cx: &Cx) -> Option<Outcome<Target>> {
    let look = looker(action)?;
    // the real path takes the place of the one that was sent
    let real = |doomed: &Doomed| if action == "note.delete_folder" { json!({"folder": doomed.name}) } else { json!({}) };
    Some(store.read(cx, |r| look(r, args)).map(|doomed| Target::new(vec![doomed.id.clone(), doomed.state.clone()], real(&doomed), doomed.facts)))
}

/// Deletes what was asked about, and in a draft, where nobody was, what the arguments name. Without either nothing is deleted.
pub(super) fn act(store: &Access, action: &str, args: &Args, cx: &mut Cx) -> Option<Outcome<Did>> {
    let look = looker(action)?;
    let drafted = cx.preview() == Preview::Always;
    let target = cx.target().map(<[String]>::to_vec);
    let deleted = store.write_near(cx, |r| place(r, args), |e| {
        // what a question named is no matter in a draft, where nobody was asked about one note
        let doomed = match target.as_deref().filter(|_| !drafted) {
            Some([id, state]) => match again(e, action, id)? {
                Some(now) if now.state == *state => now,
                now => return Ok(Err(now.is_some())),
            },
            None if drafted => look(e, args)?,
            _ => return Ok(Err(true)),
        };
        if action == "note.delete" {
            note::delete(e, &doomed.id)?;
        } else if doomed.stays {
            folder::empty(e, &doomed.id, true)?;
        } else {
            folder::delete(e, &doomed.id, true)?;
        }
        Ok(Ok(doomed))
    });
    Some(match deleted {
        Ok(Ok(doomed)) => {
            let message = match action {
                "note.delete" => "removed",
                _ if doomed.stays => "folder_emptied",
                _ => "folder_removed",
            };
            Ok(Did::wrote(message, doomed.name, doomed.facts))
        }
        // it is there and different, or gone
        Ok(Err(there)) => Err(No::new(if there { "changed" } else { "not_found" }, json!({}))),
        Err(no) => Err(no),
    })
}

type Look = fn(&Reader, &Args) -> Result<Doomed>;

fn looker(action: &str) -> Option<Look> {
    match action {
        "note.delete" => Some(|r, args| a_note(r, named(r, args, "id")?)),
        "note.delete_folder" => Some(|r, args| a_folder(r, folder_at(r, args, "folder")?.unwrap_or_default())),
        _ => None,
    }
}

/// The same thing as it is now, `None` when it is gone.
fn again(r: &Reader, action: &str, id: &str) -> Result<Option<Doomed>> {
    let (table, look): (_, fn(&Reader, String) -> Result<Doomed>) = if action == "note.delete" { (Table::Note, a_note) } else { (Table::Folder, a_folder) };
    Ok(match r.get(table, id)? {
        Some(_) => Some(look(r, id.to_string())?),
        None => None,
    })
}

fn a_note(r: &Reader, id: String) -> Result<Doomed> {
    let (note, text) = notes::get(r, &id)?;
    let folder = path(r, note.folder_id.as_deref())?;
    let state = state(&(&note.title, &text, &folder));
    let start = Some(notes::preview(&note.title, &text)).filter(|start| !start.is_empty());
    let facts = known(json!({"title": note.title, "folder": folder, "text": start}));
    Ok(Doomed { id, state, name: note.title, facts, stays: false })
}

fn a_folder(r: &Reader, id: String) -> Result<Doomed> {
    if id.is_empty() {
        return Err(Refusal::Invalid { field: "folder".into(), fault: None }.into());
    }
    let tree = notes::tree(r, Some(&id), Sort::default(), Extent { depth: usize::MAX, lines: usize::MAX, skip: 0 })?;
    let (mut content, mut folders) = (Vec::new(), 0);
    let mut open: Vec<&Branch> = vec![&tree];
    while let Some(branch) = open.pop() {
        content.extend(branch.folder.iter().map(|folder| (folder.id.as_str(), folder.name.as_str(), 0)));
        content.extend(branch.notes.iter().map(|note| (note.id.as_str(), note.title.as_str(), note.modified_at)));
        folders += branch.folders.len();
        open.extend(&branch.folders);
    }
    content.sort_unstable();
    let name = tree.path.join("/");
    let stays = notes::known_inbox(r)?.is_some_and(|inbox| inbox == id);
    let facts = known(json!({"folder": name, "notes": tree.total, "folders": (folders > 0).then_some(folders), "stays": stays.then_some(true)}));
    Ok(Doomed { state: state(&(&name, content)), id, name, facts, stays })
}

/// Only compared with another one of the same process.
pub(super) fn state(of: &impl Hash) -> String {
    let mut hasher = DefaultHasher::new();
    of.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}
