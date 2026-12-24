//! Deleting from lists for the assistant: what the user is asked about, and after the yes exactly that.

use super::{canonical, collections, open};
use crate::{bare, data, meant};
use iris_core::actions::Args;
use iris_core::{Cx, Entry, EntryKind, Reply, Target};
use serde_json::{json, Value};

/// The one entry with its list, or a list with how many entries it has. Entries that are ticked off count: they go too.
pub(super) fn resolve(action: &str, args: &Args, cx: &Cx) -> Option<Result<Target, Box<Reply>>> {
    match action {
        "list.remove" => Some(picked(cx, args).map(|e| Target::new(vec![e.id], json!({"item": e.title, "list": e.collection}), json!({})))),
        "list.clear" => Some(existing(cx, args.text("list")?).map(|list| {
            let keys: Vec<String> = on(cx, &list).iter().map(meant::as_asked).collect();
            let count = json!({"count": keys.len()});
            Target::new(keys, json!({"list": list}), count)
        })),
        _ => None,
    }
}

/// `list.remove`
pub(super) fn remove(cx: &mut Cx, args: &Args) -> Reply {
    match picked(cx, args) {
        Ok(entry) => {
            cx.store.delete(&entry.id);
            cx.remember("list", &entry.collection);
            Reply::done(cx.messages.plural("removed", 1, &[("items", &entry.title)]))
        }
        Err(reply) => *reply,
    }
}

/// `list.clear`: an entry that came, or was changed, after the question was not in it, and stays.
pub(super) fn clear(cx: &mut Cx, list: &str) -> Reply {
    let list = match existing(cx, list) {
        _ if cx.target().is_some() => list.to_string(),
        Ok(list) => list,
        Err(reply) => return *reply,
    };
    let (gone, left): (Vec<Entry>, Vec<Entry>) = on(cx, &list).into_iter().partition(|e| cx.target().is_none_or(|asked| asked.contains(&meant::as_asked(e))));
    if gone.is_empty() {
        // the list has another name by now, or nothing on it is what the user was asked about
        return no_list(cx, &list);
    }
    for e in &gone {
        cx.store.delete(&e.id);
    }
    let data = json!({"list": list, "deleted": gone.len(), "left": (!left.is_empty()).then_some(left.len())});
    Reply::done(cx.msg("cleared", &[("list", &list)])).with_data(data::known(data))
}

/// There is no such list; these there are.
fn no_list(cx: &Cx, name: &str) -> Reply {
    Reply::failed(cx.msg("empty", &[("list", name)])).with_error("not_found", meant::offer("lists", &collections(cx), choice))
}

fn choice(list: &String) -> Value {
    json!({"list": list})
}

fn on(cx: &Cx, list: &str) -> Vec<Entry> {
    cx.store.all(Some(EntryKind::ListItem)).into_iter().filter(|e| e.collection == list).collect()
}

/// The name of the list that `said` names: by its name or an alias, or else the only one with `said` in its name
/// ("Einkauf" for "Einkaufsliste"). Or the reply with the lists there are: a list without entries does not exist.
fn existing(cx: &Cx, said: &str) -> Result<String, Box<Reply>> {
    let (lists, name, part) = (collections(cx), canonical(cx, &said.to_lowercase()), bare(said));
    if lists.contains(&name) {
        return Ok(name);
    }
    let fitting: Vec<String> = lists.iter().filter(|l| !part.is_empty() && bare(l).contains(&part)).cloned().collect();
    match fitting.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(Box::new(no_list(cx, &name))),
        several => Err(Box::new(Reply::failed(cx.lang.messages.get("action_unclear", &[])).with_error("ambiguous", meant::offer("choices", several, choice)))),
    }
}

/// The open entry the user confirmed, as long as it still says the same on the same list, or else the one that `item`
/// names (on `list` when given). Or the reply that says why there is none, with the entries the model can choose from.
fn picked(cx: &Cx, args: &Args) -> Result<Entry, Box<Reply>> {
    let (item, mut items) = (args.text("item").unwrap_or_default(), open(cx));
    let found = if let Some(confirmed) = cx.target() {
        items.iter().find(|e| confirmed.contains(&e.id) && e.title == item && Some(e.collection.as_str()) == args.text("list")).cloned().ok_or_else(Vec::new)
    } else {
        if let Some(list) = args.text("list") {
            let list = existing(cx, list)?;
            items.retain(|e| e.collection == list);
        }
        meant::one(&items, item)
    };
    let choice = |e: &Entry| json!({"item": meant::beginning(&e.title), "list": e.collection});
    found.map_err(|fitting| {
        Box::new(match fitting.is_empty() {
            true => Reply::failed(cx.msg("not_found", &[])).with_error("not_found", meant::offer("items", &items, choice)),
            false => Reply::failed(cx.lang.messages.get("action_unclear", &[])).with_error("ambiguous", meant::offer("choices", &fitting, choice)),
        })
    })
}
