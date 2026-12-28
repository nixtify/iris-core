//! The tool that begins a draft before the first change (`entry.draft`). Larger changes begin one by themselves
//! ([`crate::workspace::Access::write`]); a model that knows it is about to rebuild something says so first, and the
//! user then sees all of it at once.

use crate::data::known;
use crate::workspace::{about, Access, Outcome};
use iris_core::actions::Args;
use iris_core::{Cx, Reply, Skill};
use iris_store::notes::folder;
use iris_store::refusal;
use iris_store::workspace::{Reader, Scope};
use iris_store::Workspace;
use serde_json::{json, Value};
use std::sync::Arc;

/// Without a workspace every request is answered with `unavailable`.
#[derive(Default)]
pub struct Drafts(Access);

impl Drafts {
    pub fn over(workspace: Arc<Workspace>) -> Self {
        Self(Access(Some(workspace)))
    }
}

impl Skill for Drafts {
    fn manifest(&self) -> &'static str {
        include_str!("../data/draft/skill.toml")
    }

    fn language(&self, code: &str) -> Option<&'static str> {
        match code {
            "de" => Some(include_str!("../data/draft/de.toml")),
            "en" => Some(include_str!("../data/draft/en.toml")),
            _ => None,
        }
    }

    fn handle(&self, _intent: &str, _cx: &mut Cx) -> Option<Reply> {
        None
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        let begun = (action == "entry.draft").then(|| begin(&self.0, args, cx))?;
        Some(begun.map_or_else(|no| no.reply(cx), |data| Reply::done("").with_data(data)))
    }
}

/// `only`: the draft holds this folder and what is below it, not the rest.
fn begin(store: &Access, args: &Args, cx: &mut Cx) -> Outcome<Value> {
    let place = |r: &Reader| -> refusal::Result<Option<Scope>> {
        let folder = args.text("folder").map(|path| folder::resolve(r, path).map_err(about("folder"))).transpose()?;
        Ok(folder.map(Scope::Folder))
    };
    // a slip in the path shows now and not only where the draft needs it
    store.read(cx, |r| place(r).map(drop))?;
    let draft = store.begin(cx, &place)?;
    let only = match draft.scope() {
        Some(Scope::Folder(id)) => Some(store.read(cx, |r| folder::path_of(r, id))?),
        _ => None,
    };
    cx.went_into_draft();
    Ok(known(json!({"only": only})))
}
