//! Lists: add (in one sentence, as "and also …", or guided), read, tick off, remove, empty.
//!
//! A list is named by what is on it: "Einkaufsliste", "Einkaufszettel" and "Liste Einkauf" are
//! the list "Einkauf". The list talked about last is remembered for ten minutes, so "und noch
//! Käse" and "lösche Milch" need no name.

mod emptying;
mod names;
mod similar;
mod still;
mod swap;
mod target;

use crate::{join, strip};
use crate::denied::{self, exception, refused, Does};
use names::named_in;
use iris_core::actions::Args;
use iris_core::text::capitalise;
use iris_core::{Card, Cx, Entry, EntryKind, Reply, Skill, Target};
use serde_json::json;

pub struct Lists;

const RECENT_MS: i64 = 600_000;

impl Skill for Lists {
    fn manifest(&self) -> &'static str {
        include_str!("../data/lists/skill.toml")
    }

    fn language(&self, code: &str) -> Option<&'static str> {
        match code {
            "de" => Some(include_str!("../data/lists/de.toml")),
            "en" => Some(include_str!("../data/lists/en.toml")),
            _ => None,
        }
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        let list = args.text("list").map(|l| canonical(cx, &l.to_lowercase()));
        Some(match action {
            "list.add" => add_items(cx, Some(list?), false, args.texts("items")),
            "list.check_all" => check_all(cx, &list?),
            "list.check_common" => check_common(cx, &list?, &canonical(cx, &args.text("other")?.to_lowercase())),
            "list.show" => show(cx, list.or_else(|| cx.recall("list", RECENT_MS)).or_else(|| collections(cx).into_iter().next())),
            "list.check" => check_item(cx, list, args.text("item")?),
            "list.remove" => target::remove(cx, args),
            "list.move" => {
                let to = canonical(cx, &args.text("to")?.to_lowercase());
                edit_item(cx, list, args.text("item")?, |e| Entry { collection: to.clone(), ..e })
            }
            "list.rename" => {
                let text = args.text("new_text")?.to_string();
                edit_item(cx, list, args.text("item")?, |e| Entry { title: text.clone(), ..e })
            }
            // the agent only gets here after the user confirmed
            "list.clear" => target::clear(cx, args.text("list")?),
            _ => return None,
        })
    }

    fn resolve(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Result<Target, Box<Reply>>> {
        target::resolve(action, args, cx)
    }

    fn handle(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        let state_list = cx.state["list"].as_str().map(str::to_string);
        match intent {
            denied::UNSURE => denied::answered(cx),
            "add" | "there" | "off" | "put" | "check" | "remove" | "check_all" | "clear" if still::asks(cx) => still::told(cx),
            "off" | "check" | "remove" | "check_all" | "clear" if still::later(cx) => Some(Reply::failed(cx.lang.messages.get("not_later", &[]))),
            "swap" => swap::swap(cx),
            "add" | "there" | "put" | "buy" | "more" if cx.expr("not_added").is_some_and(|re| re.is_match(&cx.utt.norm)) || denied::stays(cx).iter().all(|s| *s) => Some(Reply::done(cx.msg("left_alone", &[]))),
            "add" | "there" | "put" => Some(add(cx, None, false)),
            "add.confirm" => add_confirmed(cx),
            // "Ich muss Milch kaufen": the shopping list, without asking
            "buy" => {
                let list = cx.table("defaults", "list").map(str::to_string);
                Some(add(cx, list, false))
            }
            "more" => {
                // "und erstelle einen Wecker …" is a new command, not one more entry
                let rest = cx.span("rest");
                if rest.len() > 9 || cx.utt.tokens.get(rest.start).is_some_and(|t| cx.list("sentence_start").contains(&t.norm)) {
                    return None;
                }
                let list = cx.recall("list", RECENT_MS)?;
                Some(add(cx, Some(list), false))
            }
            "guided" => {
                if let Some(question) = refused(cx, Does::End, &vec![false; cx.utt.len()]) {
                    return Some(question);
                }
                cx.ask("add.list", json!({}));
                Some(Reply::question(cx.msg("ask_list", &[])))
            }
            // "Nicht auf die Einkaufsliste", "Ja" and "Beide": asked once more
            "add.list" if names_no_list(cx) || (!cx.list("any_list").contains(&cx.utt.norm) && denied::denies(cx, &vec![false; cx.utt.len()])) => {
                if named(cx).is_none() && !names_no_list(cx) {
                    return Some(Reply::done(cx.msg("left_alone", &[])));
                }
                let state = cx.state.clone();
                cx.ask("add.list", state);
                Some(Reply::question(cx.msg("ask_list", &[])))
            }
            "add.list" => {
                let any = || cx.list("any_list").contains(&cx.utt.norm).then(|| any_list(cx)).flatten();
                let list = any().or_else(|| named(cx)).or_else(|| cx.utt.tokens.last().map(|t| canonical(cx, &t.norm)))?;
                // the entries said before the question are put on the list that was just named
                let kept: Vec<String> = cx.state["items"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
                if !kept.is_empty() {
                    return Some(add_items(cx, Some(list), false, kept));
                }
                cx.ask("add.items", json!({ "list": list }));
                Some(Reply::question(cx.msg("ask_items", &[("list", &list)])))
            }
            "add.items" | "add.more" => {
                if looks_like_a_new_sentence(cx) {
                    return None;
                }
                if cx.lang.dialog.is_done(&cx.utt.norm) {
                    return Some(Reply::done(cx.msg("finished", &[])));
                }
                Some(add(cx, state_list, true))
            }
            "read" | "peek" => Some(read(cx)),
            "read_all" => Some(read_all(cx)),
            "check" => mark(cx, true),
            "remove" => mark(cx, false),
            "off" => similar::ask(cx),
            "remove.which" => similar::which(cx),
            "remove.confirm" => similar::answered(cx),
            "check_all" => everything(cx, true),
            "clear" => everything(cx, false),
            "clear.which" => emptying::which(cx),
            "clear.confirm" => Some(emptying::confirmed(cx)),
            _ => None,
        }
    }

    fn guess(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        if intent == "remove" && !still::asks(cx) { similar::ask(cx) } else { None }
    }
}

fn open(cx: &Cx) -> Vec<Entry> {
    cx.store.all(Some(EntryKind::ListItem)).into_iter().filter(|e| e.pending).collect()
}

/// Lists that have entries, the fullest first.
fn collections(cx: &Cx) -> Vec<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for e in cx.store.all(Some(EntryKind::ListItem)) {
        match counts.iter_mut().find(|(name, _)| *name == e.collection) {
            Some(slot) => slot.1 += 1,
            None => counts.push((e.collection, 1)),
        }
    }
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    counts.into_iter().map(|(name, _)| name).collect()
}

fn key(name: &str) -> String {
    name.to_lowercase().trim().trim_end_matches('s').to_string()
}

/// The stored name for what was said: an alias, a list that exists already, or the word itself.
fn canonical(cx: &Cx, stem: &str) -> String {
    if let Some(alias) = cx.table("list_alias", stem) {
        return alias.to_string();
    }
    collections(cx).into_iter().find(|c| key(c) == key(stem)).unwrap_or_else(|| capitalise(stem))
}

/// The list the sentence names, if it names one.
fn named(cx: &Cx) -> Option<String> {
    let re = cx.expr("list_name")?;
    let own = |c: &regex::Captures| c.name("b").is_none_or(|b| !begins_anew(cx, cx.utt.token_range(b.range()).start));
    re.captures_iter(&cx.utt.norm).filter(own).filter_map(|c| c.name("a").or_else(|| c.name("b")).map(|m| m.as_str().to_string())).find(|stem| !cx.list("list_stop").contains(stem)).map(|stem| canonical(cx, &stem))
}

/// Whether the word at `i` is no name of the list in front of it: "auf die Liste, Eier", "auf die Liste keine Eier".
fn begins_anew(cx: &Cx, i: usize) -> bool {
    i > 0 && (cx.utt.tokens[i - 1].sep || cx.lang.negation.word.0.is_match(&cx.utt.tokens[i].norm))
}

/// The list meant when none is named: the recent one, the only one, or for a first entry the default.
fn implied(cx: &Cx) -> Option<String> {
    if let Some(recent) = cx.recall("list", RECENT_MS) {
        return Some(recent);
    }
    let all = collections(cx);
    // exactly one list: that one. Otherwise the user is asked ("Auf welche Liste?").
    match all.len() {
        1 => all.into_iter().next(),
        _ => None,
    }
}

/// Whether the answer to "Auf welche Liste?" is none: "Ja", "Beide", "Welche gibt es?".
fn names_no_list(cx: &Cx) -> bool {
    let asks = || cx.utt.tokens.first().is_some_and(|t| cx.list("sentence_start").contains(&t.norm)) && !cx.list("any_list").contains(&cx.utt.norm);
    cx.lang.dialog.is_yes(&cx.utt.norm) || cx.list("not_a_list").contains(&cx.utt.norm) || (named(cx).is_none() && asks())
}

/// The list for "Ist egal": the usual one, unless there are others only. Then the fullest.
fn any_list(cx: &Cx) -> Option<String> {
    let (all, usual) = (collections(cx), cx.table("defaults", "list").map(str::to_string));
    usual.filter(|u| all.is_empty() || all.contains(u)).or_else(|| all.into_iter().next())
}

fn in_list_phrase(cx: &Cx) -> Vec<bool> {
    let mut hit = vec![false; cx.utt.len()];
    if let Some(re) = cx.expr("list_phrase") {
        for m in re.find_iter(&cx.utt.norm) {
            let phrase = cx.utt.token_range(m.range());
            let last = phrase.end - 1;
            hit[phrase.clone()].fill(true);
            hit[last] = last == phrase.start || !begins_anew(cx, last);
        }
    }
    hit
}

/// Which words say what is to stay on a list. "Keep cups" is that only when it names an entry or ends like it ("… stays").
fn kept(cx: &Cx) -> Vec<bool> {
    let (mut kept, words) = (denied::stays(cx), cx.utt.norms());
    let runs: Vec<_> = denied::parts(0..kept.len(), |i| i + 1 < kept.len() && kept[i] != kept[i + 1]);
    for run in runs {
        let said = &words[run.clone()];
        if named_in(cx, None, said).is_empty() && !cx.expr("stays_on").is_some_and(|re| re.is_match(&said.join(" "))) {
            kept[run].fill(false);
        }
    }
    kept
}

/// The entries a sentence names: split at "und" and commas, without the list's name and the verbs around it.
fn said_items(cx: &Cx) -> Vec<String> {
    // "…, die Milch bleibt" says nothing about what comes on the list
    let skip: Vec<bool> = in_list_phrase(cx).iter().zip(kept(cx)).map(|(phrase, kept)| *phrase || kept).collect();
    let separators = cx.list("separators");
    let from = denied::leading_no(cx);
    let mut groups: Vec<Vec<usize>> = vec![Vec::new()];
    for i in cx.span("rest") {
        let token = &cx.utt.tokens[i];
        if skip[i] || i < from {
            if token.sep {
                groups.push(Vec::new());
            }
            continue;
        }
        // "Käse, aber keine Eier"
        let but = cx.list("but").contains(&token.norm) && cx.utt.tokens.get(i + 1).is_some_and(|t| cx.lang.negation.word.0.is_match(&t.norm));
        if separators.contains(&token.norm) || but {
            groups.push(Vec::new());
            continue;
        }
        groups.last_mut().unwrap().push(i);
        if token.sep {
            groups.push(Vec::new());
        }
    }
    // the target of the entry without the word "list": only when the sentence names no list
    if named(cx).is_none() {
        if let Some(re) = cx.expr("target") {
            if let Some(m) = re.find(&cx.utt.norm) {
                let cut = cx.utt.token_range(m.range());
                for g in groups.iter_mut() {
                    g.retain(|i| !cut.contains(i));
                }
            }
        }
    }
    let said = |g: &[usize]| g.iter().map(|i| cx.utt.tokens[*i].norm.as_str()).collect::<Vec<_>>().join(" ");
    let is_no = |item: &str| cx.lang.dialog.is_no(&item.to_lowercase());
    let mut items: Vec<String> = Vec::new();
    for g in groups.into_iter().map(|g| strip(cx.utt, g, cx.list("drop"), cx.list("lead"), cx.list("trail"))) {
        let words = said(&g);
        // "Setz Käse auf die Liste, keine Eier": what comes behind another entry and begins with a "not" is none
        // ("und no salt crackers" may be a name)
        let a_name = || g.len() > 2 && g[0] > 0 && separators.contains(&cx.utt.tokens[g[0] - 1].norm);
        let ruled_out = || !a_name() && items.iter().any(|item| !is_no(item)) && cx.lang.negation.word.0.is_match(&cx.utt.tokens[g[0]].norm) && denied::may_deny(cx, &words);
        if !g.is_empty() && !cx.list("placeholder").contains(&words) && !ruled_out() {
            items.push(cx.rewrite(&join(cx.utt, &g)));
        }
    }
    // "Nein, keine Eier auf die Liste"
    if items.len() > 1 && is_no(&items[0]) {
        items.remove(0);
    }
    items
}

fn spoken(cx: &Cx, titles: &[String]) -> String {
    match titles {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} {} {last}", head.join(", "), cx.lang.format.list_and),
    }
}

fn looks_like_a_new_sentence(cx: &Cx) -> bool {
    cx.utt.len() > 9 || cx.utt.tokens.first().is_some_and(|t| cx.list("sentence_start").contains(&t.norm))
}

fn add(cx: &mut Cx, list: Option<String>, guided: bool) -> Reply {
    let items = said_items(cx);
    // "Setz Milch auf die Liste, nein, Brot": instead of the milk, or of something before it?
    if items.iter().skip(1).any(|item| cx.lang.dialog.is_no(&item.to_lowercase())) {
        return denied::ask_correction(cx);
    }
    if items.iter().any(|title| denied::may_deny(cx, title)) {
        // "Setz keine Eier auf die Liste": or is there a "not" in the name of the entry?
        let question = cx.msg("confirm_add", &[("items", &spoken(cx, &items))]);
        let list = list.or_else(|| named(cx));
        cx.ask("add.confirm", json!({ "items": items, "list": list, "guided": guided }));
        return Reply::question(question);
    }
    add_items(cx, list, guided, items)
}

/// `None` when the answer is neither yes nor no: then it is a new request, and the question is dropped.
fn add_confirmed(cx: &mut Cx) -> Option<Reply> {
    if cx.lang.dialog.is_yes(&cx.utt.norm) {
        let items = serde_json::from_value(cx.state["items"].clone()).unwrap_or_default();
        let list = cx.state["list"].as_str().map(str::to_string);
        let guided = cx.state["guided"].as_bool().unwrap_or(false);
        return Some(add_items(cx, list, guided, items));
    }
    denied::answered(cx)
}

/// The entries are known (said in this sentence, or kept from the one that asked "which list?").
fn add_items(cx: &mut Cx, list: Option<String>, guided: bool, items: Vec<String>) -> Reply {
    if guided && items.is_empty() && cx.lang.dialog.is_yes(&cx.utt.norm) {
        let list = list.unwrap_or_default();
        cx.ask("add.items", json!({ "list": list }));
        return Reply::question(cx.msg("ask_items", &[("list", &list)]));
    }
    let Some(list) = list.or_else(|| named(cx)).or_else(|| implied(cx)) else {
        cx.ask("add.list", json!({ "items": items }));
        return Reply::question(cx.msg("ask_list", &[]));
    };
    if items.is_empty() {
        cx.ask("add.items", json!({ "list": list }));
        return Reply::question(cx.msg("ask_items", &[("list", &list)]));
    }
    let existing = open(cx);
    let (mut added, mut known) = (Vec::new(), Vec::new());
    for title in items {
        if existing.iter().any(|e| e.collection == list && e.title.to_lowercase() == title.to_lowercase()) || added.contains(&title) {
            known.push(title);
            continue;
        }
        let now = cx.now_ms();
        let mut entry = Entry::new(cx.new_id(), EntryKind::ListItem, title.clone(), now, &cx.host.zone());
        entry.collection = list.clone();
        cx.store.put(entry);
        added.push(title);
    }
    cx.remember("list", &list);
    let mut text = if added.is_empty() {
        cx.msg("already", &[("items", &spoken(cx, &known)), ("list", &list)])
    } else {
        cx.messages.plural("added", added.len() as i64, &[("items", &spoken(cx, &added)), ("list", &list)])
    };
    if guided {
        cx.ask("add.more", json!({ "list": list }));
        text = format!("{text} {}", cx.msg("ask_more", &[]));
    }
    let items = open(cx).into_iter().filter(|e| e.collection == list).collect();
    Reply::done(text).with_card(Card::Entries { title: list, items })
}

fn read(cx: &mut Cx) -> Reply {
    let list = named(cx).or_else(|| cx.recall("list", RECENT_MS)).or_else(|| collections(cx).into_iter().next());
    show(cx, list)
}

/// Says what is open on `list` (none: there are no lists).
fn show(cx: &mut Cx, list: Option<String>) -> Reply {
    let Some(list) = list else {
        return Reply::done(cx.msg("no_lists", &[]));
    };
    cx.remember("list", &list);
    let items: Vec<Entry> = open(cx).into_iter().filter(|e| e.collection == list).collect();
    if items.is_empty() {
        return Reply::done(cx.msg("empty", &[("list", &list)]));
    }
    let titles: Vec<String> = items.iter().map(|e| e.title.clone()).collect();
    Reply::done(cx.messages.plural("read", items.len() as i64, &[("list", &list), ("items", &spoken(cx, &titles))])).with_card(Card::Entries { title: list, items })
}

fn refers_to_a_list(cx: &Cx) -> bool {
    named(cx).is_some() || cx.utt.tokens.iter().any(|t| cx.list("entry_words").contains(&t.norm))
}

/// Ticks off (`done`) or removes the entries the sentence names. Not ours when it names none and no list either.
fn mark(cx: &mut Cx, done: bool) -> Option<Reply> {
    let list = named(cx);
    let words = cx.utt.norms();
    // "Lass die Milch drauf, lösch das Brot": the milk is none of what is asked for
    let stays = denied::stays(cx);
    let wanted = |from: usize| (from..words.len()).map(|i| if stays[i] { "," } else { words[i] }).collect::<Vec<_>>();
    let mut hits = named_in(cx, list.as_ref(), &wanted(0));
    if let Some(reply) = exception(cx, &hits).filter(|_| !hits.is_empty()) {
        return Some(reply);
    }
    // "Lösch die Milch nicht". A "not" in the name of an entry or list is none of the request
    let mut of_name = in_list_phrase(cx);
    hits.iter().for_each(|e| denied::mark_phrase(cx.utt, &e.title, &mut of_name));
    if !hits.is_empty() || refers_to_a_list(cx) {
        if done && cx.expr("not_done").is_some_and(|re| re.is_match(&cx.utt.norm)) {
            return Some(Reply::done(cx.msg("left_alone", &[])));
        }
        if let Some(reply) = refused(cx, Does::End, &of_name) {
            return Some(reply);
        }
        // "Lösch die Milch nicht, lösch das Brot": only what is named behind the comma
        if let Some(from) = denied::goes_on(cx, &of_name) {
            hits = named_in(cx, list.as_ref(), &wanted(from));
            if hits.is_empty() {
                return Some(denied::ask(cx));
            }
        }
    }
    if hits.is_empty() {
        // homework comes from the school's timetable app: it is not Iris' to tick off
        if cx.utt.tokens.iter().any(|t| cx.list("school").contains(&t.norm)) {
            return Some(Reply::failed(cx.msg("school_items", &[])));
        }
        // a sentence that names no list may be for another skill, which goes first ([`Skill::guess`])
        if let Some(question) = if done || !refers_to_a_list(cx) { None } else { similar::ask(cx) } {
            return Some(question);
        }
        return refers_to_a_list(cx).then(|| exception(cx, &[]).unwrap_or_else(|| Reply::failed(cx.msg("not_found", &[]))));
    }
    if let Some(reply) = if done { still::open_still(cx, &hits) } else { None } {
        return Some(reply);
    }
    // the same name on two lists: the recent list decides
    if let Some(recent) = cx.recall("list", RECENT_MS).filter(|r| hits.iter().any(|e| e.collection == *r)) {
        hits.retain(|e| e.collection == recent);
    }
    if !done && similar::more_said(cx, &hits) {
        return similar::ask_about(cx, &hits);
    }
    for entry in &hits {
        if done {
            cx.store.put(Entry { pending: false, ..entry.clone() });
        } else {
            cx.store.delete(&entry.id);
        }
    }
    cx.remember("list", &hits[0].collection.clone());
    let titles: Vec<String> = hits.iter().map(|e| e.title.clone()).collect();
    Some(Reply::done(cx.messages.plural(if done { "checked" } else { "removed" }, titles.len() as i64, &[("items", &spoken(cx, &titles))])))
}

/// Ticks off everything open on `list`.
fn check_all(cx: &mut Cx, list: &str) -> Reply {
    let items: Vec<Entry> = open(cx).into_iter().filter(|e| e.collection == list).collect();
    if items.is_empty() {
        return Reply::done(cx.msg("empty", &[("list", list)]));
    }
    for e in &items {
        cx.store.put(Entry { pending: false, ..e.clone() });
    }
    cx.remember("list", list);
    Reply::done(cx.msg("all_checked", &[("list", list)]))
}

/// Ticks off on `list` what is also open on `other`: decided here on the phone, so the assistant never needs to see either list.
fn check_common(cx: &mut Cx, list: &str, other: &str) -> Reply {
    let all = open(cx);
    let on_other: Vec<String> = all.iter().filter(|e| e.collection == other).map(|e| e.title.to_lowercase()).collect();
    let hits: Vec<Entry> = all.into_iter().filter(|e| e.collection == list && on_other.contains(&e.title.to_lowercase())).collect();
    if hits.is_empty() {
        return Reply::done(cx.msg("nothing_in_common", &[("list", list), ("other", other)]));
    }
    for e in &hits {
        cx.store.put(Entry { pending: false, ..e.clone() });
    }
    cx.remember("list", list);
    let titles: Vec<String> = hits.iter().map(|e| e.title.clone()).collect();
    Reply::done(cx.messages.plural("checked", titles.len() as i64, &[("items", &spoken(cx, &titles))]))
}

/// Ticks off the one open entry named `item` (on `list` when given). Several that fit: nothing happens.
fn check_item(cx: &mut Cx, list: Option<String>, item: &str) -> Reply {
    let items: Vec<Entry> = open(cx).into_iter().filter(|e| list.as_ref().is_none_or(|l| *l == e.collection)).collect();
    let entry = match crate::by_title(&items, item) {
        Ok(entry) => entry.clone(),
        Err(crate::Miss::None) => return Reply::failed(cx.msg("not_found", &[])),
        Err(crate::Miss::Several(_)) => return Reply::failed(cx.lang.messages.get("action_unclear", &[])),
    };
    cx.store.put(Entry { pending: false, ..entry.clone() });
    cx.remember("list", &entry.collection);
    Reply::done(cx.messages.plural("checked", 1, &[("items", &entry.title)]))
}

/// Changes one open entry (another list, another text): found by its text, on `list` if one is named.
fn edit_item(cx: &mut Cx, list: Option<String>, item: &str, change: impl FnOnce(Entry) -> Entry) -> Reply {
    let items: Vec<Entry> = open(cx).into_iter().filter(|e| list.as_ref().is_none_or(|l| *l == e.collection)).collect();
    let entry = match crate::by_title(&items, item) {
        Ok(entry) => entry.clone(),
        Err(crate::Miss::None) => return Reply::failed(cx.msg("not_found", &[])),
        Err(crate::Miss::Several(_)) => return Reply::failed(cx.lang.messages.get("action_unclear", &[])),
    };
    let changed = change(entry.clone());
    cx.store.put(changed.clone());
    cx.remember("list", &changed.collection);
    if changed.collection != entry.collection {
        Reply::done(cx.msg("moved", &[("item", &changed.title), ("from", &entry.collection), ("list", &changed.collection)]))
    } else {
        Reply::done(cx.msg("renamed", &[("old", &entry.title), ("item", &changed.title), ("list", &changed.collection)]))
    }
}

fn today_only(cx: &Cx) -> bool {
    let said = format!(" {} ", cx.utt.norm);
    cx.list("today").iter().any(|p| said.contains(&format!(" {p} ")))
}

fn made_today(cx: &Cx, entry: &Entry) -> bool {
    jiff::Timestamp::from_millisecond(entry.created_at).is_ok_and(|t| t.to_zoned(cx.now.time_zone().clone()).date() == cx.now.date())
}

/// What stands behind the "alle" of a sentence: "timer" in "Lösch alle Timer".
fn all_of_what(cx: &Cx) -> Option<String> {
    let what = cx.expr("all_of")?.captures(&cx.utt.norm)?.name("what")?;
    Some(what.as_str().to_string())
}

/// All entries of a list, or all of today's: tick them off, or (after asking) delete them.
fn everything(cx: &mut Cx, tick: bool) -> Option<Reply> {
    let today = today_only(cx);
    // "Hake alles ab": the list talked about last, the only list, or else every list
    let list = if today { None } else { named(cx).or_else(|| cx.recall("list", RECENT_MS)).or_else(|| implied(cx)) };
    if !today && list.is_none() && !tick && !refers_to_a_list(cx) {
        return None;
    }
    // "Lösch alle Timer" is not about the list that was talked about last
    let other = !tick && !refers_to_a_list(cx) && all_of_what(cx).is_some_and(|w| !cx.list("all_noise").contains(&w) && !cx.list("remove_noise").contains(&w));
    if other {
        return None;
    }
    // "Leere die Gartenliste" when there is only "Kindergarten": the question has the real name
    let real = list.as_ref().filter(|_| !tick).map(|l| emptying::real(cx, l)).unwrap_or_default();
    if real.len() > 1 {
        let of_name = in_list_phrase(cx);
        return Some(exception(cx, &[]).or_else(|| refused(cx, Does::End, &of_name)).unwrap_or_else(|| emptying::ask_which(cx, &real)));
    }
    let list = real.into_iter().next().or(list);
    let items: Vec<Entry> = open(cx).into_iter().filter(|e| if today || list.is_none() { today && made_today(cx, e) || (!today && list.is_none()) } else { Some(&e.collection) == list.as_ref() }).collect();
    let name = list.clone().unwrap_or_default();
    if items.is_empty() {
        return Some(Reply::done(if list.is_some() { cx.msg("empty", &[("list", &name)]) } else { cx.msg("no_lists", &[]) }));
    }
    let of_name = in_list_phrase(cx);
    if let Some(reply) = exception(cx, &[]).or_else(|| refused(cx, Does::End, &of_name)) {
        return Some(reply);
    }
    // "Lösch nicht alles, lösch die Milch"
    if denied::goes_on(cx, &of_name).is_some() {
        return Some(denied::ask(cx));
    }
    if tick {
        for e in &items {
            cx.store.put(Entry { pending: false, ..e.clone() });
        }
        return Some(Reply::done(if today { cx.msg("all_checked_today", &[]) } else { cx.msg("all_checked", &[("list", &name)]) }));
    }
    Some(emptying::ask(cx, list, today))
}

/// Every list with what is open on it.
fn read_all(cx: &mut Cx) -> Reply {
    let lists = collections(cx);
    let items = open(cx);
    if items.is_empty() {
        return Reply::done(cx.msg("no_lists", &[]));
    }
    let mut lines = Vec::new();
    for list in lists {
        let titles: Vec<String> = items.iter().filter(|e| e.collection == list).map(|e| e.title.clone()).collect();
        if !titles.is_empty() {
            lines.push(cx.msg("read_all_line", &[("list", &list), ("items", &spoken(cx, &titles))]));
        }
    }
    Reply::done(lines.join(" ")).with_card(Card::Entries { title: cx.msg("card_title", &[]), items })
}
