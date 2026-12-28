//! Notes in the core's own workspace (`iris-store`): the tools of the module `note`, and the sentences that work without
//! a language model.

mod delete;
mod look;
mod offline;
mod spoken;
mod write;

use crate::workspace::{about, Access, Outcome};
use iris_core::actions::Args;
use iris_core::{Cx, Reply, Skill, Target};
use iris_store::notes::{self, folder, Note};
use iris_store::refusal;
use iris_store::short::Ids;
use iris_store::workspace::{Reader, Scope, Table};
use iris_store::Workspace;
use serde_json::{json, Value};
use std::sync::Arc;

/// Without a workspace every request is answered with `unavailable`: there is no second place notes could go to.
#[derive(Default)]
pub struct Notes(Access);

impl Notes {
    pub fn over(workspace: Arc<Workspace>) -> Self {
        Self(Access(Some(workspace)))
    }
}

/// What a tool has done: the sentence for the user, as the key and the arguments of a message, and the facts for the
/// model. A tool that only looked has no sentence, because the model writes the answer.
struct Did {
    said: Option<(&'static str, String)>,
    data: Value,
}

impl Did {
    fn looked(data: Value) -> Self {
        Self { said: None, data }
    }

    /// `name` is what the message calls `{title}`.
    fn wrote(message: &'static str, name: impl Into<String>, data: Value) -> Self {
        Self { said: Some((message, name.into())), data }
    }
}

impl Skill for Notes {
    fn manifest(&self) -> &'static str {
        include_str!("../data/notes/skill.toml")
    }

    fn language(&self, code: &str) -> Option<&'static str> {
        match code {
            "de" => Some(include_str!("../data/notes/de.toml")),
            "en" => Some(include_str!("../data/notes/en.toml")),
            _ => None,
        }
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        let done = look::act(&self.0, action, args, cx).or_else(|| write::act(&self.0, action, args, cx)).or_else(|| delete::act(&self.0, action, args, cx))?;
        Some(answer(done, cx))
    }

    fn resolve(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Result<Target, Box<Reply>>> {
        Some(delete::resolve(&self.0, action, args, cx)?.map_err(|no| Box::new(no.reply(cx))))
    }

    fn handle(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        offline::handle(&self.0, intent, cx).unwrap_or_else(|no| Some(no.reply(cx)))
    }
}

fn answer(done: Outcome<Did>, cx: &Cx) -> Reply {
    match done {
        Ok(Did { said, data }) => Reply::done(said.map(|(message, name)| cx.msg(message, &[("title", &name), ("text", &name)])).unwrap_or_default()).with_data(data),
        Err(no) => no.reply(cx),
    }
}

/// The path of a folder, `None` for the top level.
fn path(r: &Reader, folder: Option<&str>) -> refusal::Result<Option<String>> {
    folder.map(|id| folder::path_of(r, id)).transpose()
}

/// A note as every tool names it: its short id and its title, and what it has of a folder, tags and a pin.
fn facts(r: &Reader, ids: &Ids, note: &Note) -> refusal::Result<Value> {
    Ok(crate::data::with(line(ids, note), json!({"folder": path(r, note.folder_id.as_deref())?})))
}

/// The same without the folder, for a list that says it once.
fn line(ids: &Ids, note: &Note) -> Value {
    let tags = (!note.tags.is_empty()).then_some(&note.tags);
    crate::data::known(json!({"id": ids.short(&note.id), "title": note.title, "pinned": note.pinned.then_some(true), "tags": tags}))
}

/// The whole id of the note that the argument `field` names.
fn named(r: &Reader, args: &Args, field: &str) -> refusal::Result<String> {
    Ok(Ids::of(r, Table::Note)?.find(args.text(field).unwrap_or_default(), field)?.to_string())
}

/// Where a call is about to change something: the folder it names, or the one of the note it names.
fn place(r: &Reader, args: &Args) -> refusal::Result<Option<Scope>> {
    // `into` is a note only where notes are merged
    let note = if args.text("id").is_some() { Some("id") } else { (!args.texts("ids").is_empty()).then_some("into") };
    let folder = match note {
        Some(field) => notes::get(r, &named(r, args, field)?)?.0.folder_id,
        None => folder_at(r, args, "folder")?,
    };
    Ok(folder.map(Scope::Folder))
}

/// The id of the folder at the path in the argument `field`, `None` when the call has none.
fn folder_at(r: &Reader, args: &Args, field: &str) -> refusal::Result<Option<String>> {
    args.text(field).map(|path| folder::resolve(r, path).map_err(about(field))).transpose()
}
