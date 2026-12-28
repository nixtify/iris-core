//! Ticking off and removing: the entries a sentence names, or all of a list. What is named goes at once and can be undone;
//! the user is asked before a list is emptied and before something goes that the sentence did not name.

use super::names::named_in;
use super::{apart, emptying, in_list_phrase, similar, still, All};
use crate::denied::{self, exception, refused, Does};
use crate::lists::delete::{keys, those, Doomed};
use crate::workspace::{Access, Outcome};
use iris_core::{Cx, Entry, Reply};
use iris_store::lists::item;
use serde_json::json;

/// Everything below them is ticked off too.
fn tick(store: &Access, cx: &mut Cx, entries: &[Entry]) -> Outcome<()> {
    store.write(cx, |e| entries.iter().try_for_each(|entry| item::complete(e, &entry.id).map(drop)))
}

pub(super) fn refers_to_a_list(all: &All, cx: &Cx) -> bool {
    all.named(cx).is_some() || cx.utt.tokens.iter().any(|t| cx.list("entry_words").contains(&t.norm))
}

/// Ticks off (`done`) or removes the entries the sentence names. Not ours when it names none and no list either.
pub(super) fn mark(store: &Access, cx: &mut Cx, done: bool) -> Outcome<Option<Reply>> {
    let all = All::of(store, cx)?;
    let list = all.named(cx);
    let words = cx.utt.norms();
    // "Lass die Milch drauf, lösch das Brot": the milk is none of what is asked for
    let stays = denied::stays(cx);
    let wanted = |from: usize| (from..words.len()).map(|i| if stays[i] { "," } else { words[i] }).collect::<Vec<_>>();
    let mut hits = named_in(&all, list.as_ref(), &wanted(0));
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
            hits = named_in(&all, list.as_ref(), &wanted(from));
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
        // a sentence that names no list may be for another skill, which goes first ([`iris_core::Skill::guess`])
        if let Some(question) = if done || !about_a_list { None } else { similar::ask(store, &all, cx)? } {
            return Ok(Some(question));
        }
        return Ok(about_a_list.then(|| exception(cx, &[]).unwrap_or_else(|| Reply::failed(cx.msg("not_found", &[])))));
    }
    if let Some(reply) = if done { still::open_still(cx, &hits) } else { None } {
        return Ok(Some(reply));
    }
    // the same name on two lists: the recent list decides
    if let Some(recent) = all.recent(cx).filter(|r| hits.iter().any(|e| e.collection == *r)) {
        hits.retain(|e| e.collection == recent);
    }
    if done {
        cx.remember("list", &hits[0].collection.clone());
        let titles = super::spoken(cx, &hits.iter().map(|e| e.title.clone()).collect::<Vec<_>>());
        tick(store, cx, &hits)?;
        return Ok(Some(Reply::done(cx.messages.plural("checked", hits.len() as i64, &[("items", &titles)]))));
    }
    // two of one name that are not the same: which of them was meant is not said
    if similar::more_said(cx, &hits) || !apart::alike(&apart::told(store, cx, &hits)?) {
        return similar::ask_about(store, cx, &hits).map(Some);
    }
    remove(store, cx, &hits).map(Some)
}

/// Deletes the entries that were named. With something below them more would go than was said, so the user is asked.
pub(super) fn remove(store: &Access, cx: &mut Cx, entries: &[Entry]) -> Outcome<Reply> {
    if let Some(entry) = entries.last() {
        cx.remember("list", &entry.collection);
    }
    let (asked, count) = keys(store, cx, entries.iter().map(|e| &e.id))?;
    if count > entries.len() {
        let titles: Vec<String> = entries.iter().map(|e| e.title.clone()).collect();
        return Ok(really(cx, &titles, &asked, count));
    }
    delete(store, cx, &asked)
}

/// Asks whether these go, with the number of all that would.
pub(super) fn really(cx: &mut Cx, titles: &[String], asked: &[String], count: usize) -> Reply {
    cx.ask("remove.confirm", json!({ "asked": asked }));
    Reply::question(cx.msg("confirm_remove", &[("items", &super::spoken(cx, titles)), ("n", &count.to_string())]))
}

/// Deletes what [`keys`] stand for, as far as it is still as it was.
pub(super) fn delete(store: &Access, cx: &mut Cx, asked: &[String]) -> Outcome<Reply> {
    let gone = those(store, cx, asked)?.0;
    Ok(if gone.is_empty() { Reply::failed(cx.msg("not_found", &[])) } else { removed(cx, &gone) })
}

pub(super) fn removed(cx: &Cx, gone: &[Doomed]) -> Reply {
    let titles: Vec<String> = gone.iter().map(|item| item.title.clone()).collect();
    Reply::done(cx.messages.plural("removed", titles.len() as i64, &[("items", &super::spoken(cx, &titles))]))
}

fn today_only(cx: &Cx) -> bool {
    let said = format!(" {} ", cx.utt.norm);
    cx.list("today").iter().any(|p| said.contains(&format!(" {p} ")))
}

pub(super) fn made_today(cx: &Cx, entry: &Entry) -> bool {
    jiff::Timestamp::from_millisecond(entry.created_at).is_ok_and(|t| t.to_zoned(cx.now.time_zone().clone()).date() == cx.now.date())
}

/// What stands behind the "alle" of a sentence: "timer" in "Lösch alle Timer".
fn all_of_what(cx: &Cx) -> Option<String> {
    let what = cx.expr("all_of")?.captures(&cx.utt.norm)?.name("what")?;
    Some(what.as_str().to_string())
}

/// All entries of a list, or all of today's: tick them off, or (after asking) delete them.
pub(super) fn everything(store: &Access, cx: &mut Cx, tick_off: bool) -> Outcome<Option<Reply>> {
    let all = All::of(store, cx)?;
    let today = today_only(cx);
    // "Hake alles ab": the list talked about last, the only list, or else every list
    let list = if today { None } else { all.named(cx).or_else(|| all.implied(cx)) };
    if !today && list.is_none() && !tick_off && !refers_to_a_list(&all, cx) {
        return Ok(None);
    }
    // "Lösch alle Timer" is not about the list that was talked about last
    let of_a_list = |what: String| cx.list("all_noise").contains(&what) || cx.list("remove_noise").contains(&what);
    if !tick_off && !refers_to_a_list(&all, cx) && all_of_what(cx).is_some_and(|what| !of_a_list(what)) {
        return Ok(None);
    }
    let of_name = in_list_phrase(cx);
    // "Leere die Gartenliste" when there is only "Kindergarten": the question has the real name
    let real = list.as_ref().filter(|_| !tick_off).map(|name| emptying::real(&all, name)).unwrap_or_default();
    if real.len() > 1 {
        return Ok(Some(exception(cx, &[]).or_else(|| refused(cx, Does::End, &of_name)).unwrap_or_else(|| emptying::ask_which(cx, &real))));
    }
    let list = real.into_iter().next().or(list);
    let meant = |e: &&Entry| if today { made_today(cx, e) } else { list.as_ref().is_none_or(|list| *list == e.collection) };
    let items: Vec<Entry> = all.open().filter(meant).cloned().collect();
    let name = list.clone().unwrap_or_default();
    if items.is_empty() {
        return Ok(Some(Reply::done(if list.is_some() { cx.msg("empty", &[("list", &name)]) } else { cx.msg("no_lists", &[]) })));
    }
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
    emptying::ask(store, &all, cx, list, today).map(Some)
}
