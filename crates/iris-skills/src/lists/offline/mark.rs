//! Ticking off and removing: the entries a sentence names, or all of a list. One that is named goes at once and can be
//! undone; before several go, the user is asked.

use super::{in_list_phrase, All};
use crate::denied::{self, exception, refused, Does};
use crate::workspace::{Access, Outcome};
use iris_core::{Cx, Entry, Reply};
use iris_store::lists::item;
use iris_store::workspace::Table;
use serde_json::json;

pub(super) fn handle(store: &Access, intent: &str, cx: &mut Cx) -> Outcome<Option<Reply>> {
    match intent {
        "check" => mark(store, cx, true),
        "remove" => mark(store, cx, false),
        "check_all" => everything(store, cx, true),
        "clear" => everything(store, cx, false),
        _ => confirmed(store, cx).map(Some),
    }
}

/// Everything below them is ticked off too.
fn tick(store: &Access, cx: &mut Cx, entries: &[Entry]) -> Outcome<()> {
    store.write(cx, |e| entries.iter().try_for_each(|entry| item::complete(e, &entry.id).map(drop)))
}

fn refers_to_a_list(all: &All, cx: &Cx) -> bool {
    all.named(cx).is_some() || cx.utt.tokens.iter().any(|t| cx.list("entry_words").contains(&t.norm))
}

/// The open entries (on `list` when given) that `words` name.
fn named_in(all: &All, list: Option<&String>, words: &[&str]) -> Vec<Entry> {
    let said = format!(" {} ", words.join(" "));
    all.open().filter(|e| list.is_none_or(|l| *l == e.collection)).filter(|e| said.contains(&format!(" {} ", e.title.to_lowercase()))).cloned().collect()
}

/// Ticks off (`done`) or removes the entries the sentence names. Not ours when it names none and no list either.
fn mark(store: &Access, cx: &mut Cx, done: bool) -> Outcome<Option<Reply>> {
    let all = All::of(store, cx)?;
    let list = all.named(cx);
    let words = cx.utt.norms();
    let mut hits = named_in(&all, list.as_ref(), &words);
    if let Some(reply) = exception(cx, &hits).filter(|_| !hits.is_empty()) {
        return Ok(Some(reply));
    }
    let about_a_list = refers_to_a_list(&all, cx);
    // "Lösch die Milch nicht". A "not" in the name of an entry or list is none of the request
    let mut of_name = in_list_phrase(cx);
    hits.iter().for_each(|e| denied::mark_phrase(cx.utt, &e.title, &mut of_name));
    if !hits.is_empty() || about_a_list {
        if done && cx.expr("not_done").is_some_and(|re| re.is_match(&cx.utt.norm)) {
            return Ok(Some(Reply::done(cx.msg("left_alone", &[]))));
        }
        if let Some(reply) = refused(cx, Does::End, &of_name) {
            return Ok(Some(reply));
        }
        // "Lösch die Milch nicht, lösch das Brot": only what is named behind the comma
        if let Some(from) = denied::goes_on(cx, &of_name) {
            hits = named_in(&all, list.as_ref(), &words[from..]);
            if hits.is_empty() {
                return Ok(Some(denied::ask(cx)));
            }
        }
    }
    if hits.is_empty() {
        // homework comes from the school's timetable app: it is not Iris' to tick off
        if cx.utt.tokens.iter().any(|t| cx.list("school").contains(&t.norm)) {
            return Ok(Some(Reply::failed(cx.msg("school_items", &[]))));
        }
        return Ok(about_a_list.then(|| exception(cx, &[]).unwrap_or_else(|| Reply::failed(cx.msg("not_found", &[])))));
    }
    // the same name on two lists: the recent list decides
    if let Some(recent) = all.recent(cx).filter(|r| hits.iter().any(|e| e.collection == *r)) {
        hits.retain(|e| e.collection == recent);
    }
    cx.remember("list", &hits[0].collection.clone());
    let titles = super::spoken(cx, &hits.iter().map(|e| e.title.clone()).collect::<Vec<_>>());
    if done {
        tick(store, cx, &hits)?;
        return Ok(Some(Reply::done(cx.messages.plural("checked", hits.len() as i64, &[("items", &titles)]))));
    }
    let with_subtasks = store.read(|r| hits.iter().try_fold(0, |n, e| Ok(n + 1 + item::below(r, &e.id)?.len())))?;
    if with_subtasks > 1 {
        cx.ask("remove.confirm", json!({"ids": hits.iter().map(|e| &e.id).collect::<Vec<_>>()}));
        return Ok(Some(Reply::question(cx.msg("confirm_remove", &[("items", &titles), ("n", &with_subtasks.to_string())]))));
    }
    delete(store, cx, &hits.iter().map(|e| e.id.clone()).collect::<Vec<_>>())?;
    Ok(Some(Reply::done(cx.messages.plural("removed", 1, &[("items", &titles)]))))
}

/// Deletes those that are still there, and says how many went.
fn delete(store: &Access, cx: &mut Cx, ids: &[String]) -> Outcome<usize> {
    store.write(cx, |e| {
        let mut there = Vec::new();
        for id in ids {
            there.extend(e.get(Table::Task, id)?.map(|_| id.as_str()));
        }
        item::delete(e, &there, true)
    })
}

fn today_only(cx: &Cx) -> bool {
    let said = format!(" {} ", cx.utt.norm);
    cx.list("today").iter().any(|p| said.contains(&format!(" {p} ")))
}

fn made_today(cx: &Cx, entry: &Entry) -> bool {
    jiff::Timestamp::from_millisecond(entry.created_at).is_ok_and(|t| t.to_zoned(cx.now.time_zone().clone()).date() == cx.now.date())
}

/// All entries of a list, or all of today's: tick them off, or (after asking) delete them.
fn everything(store: &Access, cx: &mut Cx, tick_off: bool) -> Outcome<Option<Reply>> {
    let all = All::of(store, cx)?;
    let today = today_only(cx);
    // "Hake alles ab": the list talked about last, the only list, or else every list
    let list = if today { None } else { all.named(cx).or_else(|| all.implied(cx)) };
    if !today && list.is_none() && !tick_off && !refers_to_a_list(&all, cx) {
        return Ok(None);
    }
    // what is ticked off goes too when a list is emptied
    let meant = |e: &&Entry| if today { made_today(cx, e) } else { list.as_ref().is_none_or(|list| *list == e.collection) };
    let ids: Vec<String> = all.entries.iter().filter(meant).map(|e| e.id.clone()).collect();
    let items: Vec<Entry> = all.open().filter(meant).cloned().collect();
    let name = list.clone().unwrap_or_default();
    if items.is_empty() {
        return Ok(Some(Reply::done(if list.is_some() { cx.msg("empty", &[("list", &name)]) } else { cx.msg("no_lists", &[]) })));
    }
    let of_name = in_list_phrase(cx);
    if let Some(reply) = exception(cx, &[]).or_else(|| refused(cx, Does::End, &of_name)) {
        return Ok(Some(reply));
    }
    // "Lösch nicht alles, lösch die Milch"
    if denied::goes_on(cx, &of_name).is_some() {
        return Ok(Some(denied::ask(cx)));
    }
    if tick_off {
        tick(store, cx, &items)?;
        return Ok(Some(Reply::done(if today { cx.msg("all_checked_today", &[]) } else { cx.msg("all_checked", &[("list", &name)]) })));
    }
    let count = ids.len() as i64;
    let key = match (today, &list) {
        (true, _) => "confirm_clear_today",
        (false, Some(_)) => "confirm_clear",
        (false, None) => "confirm_clear_all",
    };
    cx.ask("clear.confirm", json!({"list": list, "today": today, "ids": ids}));
    Ok(Some(Reply::question(cx.messages.plural(key, count, &[("list", &name)]))))
}

/// The answer to one of the questions above. What came onto a list since then was not asked about, and stays.
fn confirmed(store: &Access, cx: &mut Cx) -> Outcome<Reply> {
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return Ok(Reply::done(cx.msg("kept", &[])));
    }
    let ids: Vec<String> = serde_json::from_value(cx.state["ids"].clone()).unwrap_or_default();
    let count = delete(store, cx, &ids)?;
    let list = cx.state["list"].as_str().unwrap_or_default().to_string();
    let today = cx.state["today"].as_bool() == Some(true);
    Ok(Reply::done(match (today, list.is_empty()) {
        (true, _) => cx.msg("cleared_today", &[]),
        (false, false) => cx.msg("cleared", &[("list", &list)]),
        (false, true) => cx.messages.plural("removed_all", count as i64, &[]),
    }))
}
