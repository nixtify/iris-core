//! Bringing in what the phone kept in its own table before the workspace.

use super::answer::{failed, refused, request, Answer};
use iris_core::{Entry, LangPack};
use iris_store::steps::persistent;
use iris_store::workspace::{Error, Origin};
use iris_store::{lists, notes, refusal, Workspace};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Import {
    lang: String,
    entries: Vec<Value>,
}

pub(super) fn run(store: &Workspace, json: &str) -> Answer {
    let Import { lang, entries } = request(json)?;
    // the phone deletes its rows afterwards, so none may be passed over in silence
    let read = |(at, entry)| serde_json::from_value::<Entry>(entry).map_err(|_| json!({"error": "protocol", "at": format!("entries[{at}]")}));
    let entries = entries.into_iter().enumerate().map(read).collect::<Result<Vec<_>, _>>()?;
    let packs = LangPack::builtin();
    let pack = packs.iter().find(|pack| pack.code == lang).or_else(|| packs.iter().find(|pack| pack.code == "en")).expect("English is built in");
    let word = |key: &str| pack.messages.get(key, &[]);
    let (inbox, unnamed, untitled) = (word("workspace.inbox"), word("workspace.unnamed_list"), word("export.untitled"));

    let is_busy = |e: &Error| matches!(e, Error::Busy);
    let step = persistent(|| store.begin_step(Origin::Import, None, ""), is_busy).map_err(failed)?;
    let import = || {
        store.try_edit(&step, |e| {
            let notes = notes::import(e, &entries, &inbox, &untitled)?;
            Ok(json!({"notes": notes, "list_items": lists::import(e, &entries, &unnamed, &untitled)?}))
        })
    };
    let done = persistent(import, |e| matches!(e, refusal::Error::Store(e) if is_busy(e)));
    // an open step of an import is in nobody's way
    let _ = persistent(|| store.end_step(&step), is_busy);
    done.map_err(refused)
}
