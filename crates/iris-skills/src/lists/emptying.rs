//! "Leere die Einkaufsliste", without a model: which list, the question, and after the yes exactly what it was about.

use super::{collections, made_today, named, similar, spoken};
use crate::meant;
use iris_core::{Cx, Entry, EntryKind, Reply};
use serde_json::json;

/// The list there is for the one the sentence names: itself, or the ones with its name in theirs ("Garten" for
/// "Kindergarten"). The question then has the real name.
pub(super) fn real(cx: &Cx, list: &str) -> Vec<String> {
    let lists = collections(cx);
    if lists.iter().any(|l| l == list) {
        return vec![list.to_string()];
    }
    lists.into_iter().filter(|l| l.to_lowercase().contains(&list.to_lowercase())).collect()
}

/// Asks before the entries of `list` go, or those of today. `list` is `None` when the sentence leaves open which one.
pub(super) fn ask(cx: &mut Cx, list: Option<String>, today: bool) -> Reply {
    if list.is_none() && !today {
        let lists = collections(cx);
        return ask_which(cx, &lists);
    }
    let name = list.unwrap_or_default();
    // what is ticked off goes too, so it counts
    let asked: Vec<String> = all(cx).iter().filter(|e| if today { made_today(cx, e) } else { e.collection == name }).map(meant::as_asked).collect();
    let key = if today { "confirm_clear_today" } else { "confirm_clear" };
    let question = cx.messages.plural(key, asked.len() as i64, &[("list", &name)]);
    cx.ask("clear.confirm", json!({ "list": name, "today": today, "asked": asked }));
    Reply::question(question)
}

pub(super) fn ask_which(cx: &mut Cx, lists: &[String]) -> Reply {
    let lists = spoken(cx, lists);
    cx.ask("clear.which", json!({}));
    Reply::question(cx.msg("which_clear", &[("lists", &lists)]))
}

/// The answer to "which list?": its name, or a part that only one has, and nothing else, because "Das Obst bleibt" names
/// one too. `None` for another sentence, which is then a request of its own; with a list in it ("Die Obstliste bleibt") it
/// would be one to add something, so there everything stays.
pub(super) fn which(cx: &mut Cx) -> Option<Reply> {
    let kept = named(cx).map(|_| Reply::done(cx.msg("kept", &[])));
    let said = similar::said(cx).join(" ");
    let name = match (said.is_empty(), named(cx)) {
        (true, name) => name?,
        (false, None) if said.chars().count() >= similar::SHORTEST => said,
        _ => return kept,
    };
    let list = collections(cx).into_iter().find(|l| l.to_lowercase() == name.to_lowercase());
    match (list, real(cx, &name).as_slice()) {
        (Some(list), _) => Some(ask(cx, Some(list), false)),
        (None, [one]) => Some(ask(cx, Some(one.clone()), false)),
        _ => kept,
    }
}

/// The answer to "really delete them?". An entry that came or was changed after the question was not
/// in it, and stays; so does one that is on another list by now.
pub(super) fn confirmed(cx: &mut Cx) -> Reply {
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return Reply::done(cx.msg("kept", &[]));
    }
    let today = cx.state["today"].as_bool().unwrap_or(false);
    let list = cx.state["list"].as_str().unwrap_or_default().to_string();
    let asked = cx.state["asked"].as_array().cloned().unwrap_or_default();
    let there: Vec<Entry> = all(cx).into_iter().filter(|e| if today { made_today(cx, e) } else { e.collection == list }).collect();
    let (gone, left): (Vec<Entry>, Vec<Entry>) = there.into_iter().partition(|e| asked.iter().any(|a| *a == meant::as_asked(e)));
    for e in &gone {
        cx.store.delete(&e.id);
    }
    if !left.is_empty() {
        let titles: Vec<String> = gone.iter().map(|e| e.title.clone()).collect();
        return match titles.len() {
            0 => Reply::failed(cx.msg("not_found", &[])),
            n => Reply::done(cx.messages.plural("removed", n as i64, &[("items", &spoken(cx, &titles))])),
        };
    }
    Reply::done(if today { cx.msg("cleared_today", &[]) } else { cx.msg("cleared", &[("list", &list)]) })
}

fn all(cx: &Cx) -> Vec<Entry> {
    cx.store.all(Some(EntryKind::ListItem))
}
