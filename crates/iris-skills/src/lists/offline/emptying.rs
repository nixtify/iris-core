//! "Leere die Einkaufsliste": which list, the question, and after the yes exactly what it was about.

use super::{similar, spoken, All};
use crate::lists::delete::{keys, those};
use crate::workspace::{Access, Outcome};
use iris_core::{Cx, Entry, Reply};
use serde_json::json;

/// The list there is for the one the sentence names: itself, or the ones with its name in theirs ("Garten" for
/// "Kindergarten"). The question then has the real name.
pub(super) fn real(all: &All, list: &str) -> Vec<String> {
    if all.lists.iter().any(|l| l.name == list) {
        return vec![list.to_string()];
    }
    all.names().into_iter().filter(|l| l.to_lowercase().contains(&list.to_lowercase())).map(str::to_string).collect()
}

/// What a question is about: everything on `list`, also what is ticked off, because it goes too, or what was made today.
fn meant<'a>(all: &'a All, cx: &'a Cx, list: &'a str, today: bool) -> impl Iterator<Item = &'a Entry> {
    all.entries.iter().filter(move |e| if today { super::mark::made_today(cx, e) } else { e.collection == list })
}

/// Asks before the entries of `list` go, or those of today. `list` is `None` when the sentence leaves open which one.
pub(super) fn ask(store: &Access, all: &All, cx: &mut Cx, list: Option<String>, today: bool) -> Outcome<Reply> {
    if list.is_none() && !today {
        let lists: Vec<String> = all.names().into_iter().filter(|name| all.entries.iter().any(|e| e.collection == *name)).map(str::to_string).collect();
        return Ok(ask_which(cx, &lists));
    }
    let name = list.unwrap_or_default();
    let (asked, count) = keys(store, cx, meant(all, cx, &name, today).map(|e| &e.id))?;
    if count == 0 {
        return Ok(Reply::done(cx.msg("empty", &[("list", &name)])));
    }
    let key = if today { "confirm_clear_today" } else { "confirm_clear" };
    let question = cx.messages.plural(key, count as i64, &[("list", &name)]);
    cx.ask("clear.confirm", json!({"list": name, "today": today, "asked": asked}));
    Ok(Reply::question(question))
}

pub(super) fn ask_which(cx: &mut Cx, lists: &[String]) -> Reply {
    let lists = spoken(cx, lists);
    cx.ask("clear.which", json!({}));
    Reply::question(cx.msg("which_clear", &[("lists", &lists)]))
}

/// The answer to "which list?": its name, or a part that only one has, and nothing else, because "Das Obst bleibt" names
/// one too. `None` for another sentence, which is then a request of its own; with a list in it ("Die Obstliste bleibt") it
/// would be one to add something, so there everything stays.
pub(super) fn which(store: &Access, cx: &mut Cx) -> Outcome<Option<Reply>> {
    let all = All::of(store, cx)?;
    let named = all.named(cx);
    let kept = named.is_some().then(|| Reply::done(cx.msg("kept", &[])));
    let said = similar::said(cx).join(" ");
    let name = match (said.is_empty(), named) {
        (true, Some(name)) => name,
        (true, None) => return Ok(None),
        (false, None) if said.chars().count() >= similar::SHORTEST => said,
        _ => return Ok(kept),
    };
    let list = all.lists.iter().find(|l| l.name.to_lowercase() == name.to_lowercase()).map(|l| l.name.clone());
    let list = list.or_else(|| match real(&all, &name).as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    });
    let Some(list) = list else { return Ok(kept) };
    ask(store, &all, cx, Some(list), false).map(Some)
}

/// The answer to "really delete them?". An entry that came or was changed after the question was not in it, and stays; so
/// does one that is on another list by now.
pub(super) fn confirmed(store: &Access, cx: &mut Cx) -> Outcome<Reply> {
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return Ok(Reply::done(cx.msg("kept", &[])));
    }
    let today = cx.state["today"].as_bool() == Some(true);
    let list = cx.state["list"].as_str().unwrap_or_default().to_string();
    let asked: Vec<String> = serde_json::from_value(cx.state["asked"].clone()).unwrap_or_default();
    let gone = those(store, cx, &asked)?.0;
    let left = meant(&All::of(store, cx)?, cx, &list, today).next().is_some();
    if gone.is_empty() {
        return Ok(Reply::failed(cx.msg("not_found", &[])));
    }
    Ok(if left { super::mark::removed(cx, &gone) } else { Reply::done(if today { cx.msg("cleared_today", &[]) } else { cx.msg("cleared", &[("list", &list)]) }) })
}
