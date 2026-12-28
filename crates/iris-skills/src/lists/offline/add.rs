//! Putting something on a list: in one sentence, as "and also …", or guided by questions.

use super::names::named_in;
use super::{in_list_phrase, spoken, All};
use crate::denied::{self, refused, Does};
use crate::workspace::{Access, Outcome};
use crate::{join, strip};
use iris_core::{Cx, Reply};
use iris_store::lists::list;
use iris_store::lists::{item, Content, Sort, Target};
use iris_store::text::fold_name;
use serde_json::json;

/// How much of what was dictated is kept as a title.
pub(super) const DICTATED: usize = 500;

pub(super) fn handle(store: &Access, intent: &str, cx: &mut Cx) -> Outcome<Option<Reply>> {
    let state_list = cx.state["list"].as_str().map(str::to_string);
    Ok(Some(match intent {
        "add" | "there" | "put" | "buy" | "more" if cx.expr("not_added").is_some_and(|re| re.is_match(&cx.utt.norm)) || denied::stays(cx).iter().all(|s| *s) => Reply::done(cx.msg("left_alone", &[])),
        "add" | "there" | "put" => add(store, cx, None, false)?,
        "add.confirm" => return add_confirmed(store, cx),
        // "Ich muss Milch kaufen": the shopping list, without asking
        "buy" => {
            let list = cx.table("defaults", "list").map(|name| name.to_lowercase());
            let list = list.map(|name| Ok(All::of(store, cx)?.canonical(cx, &name))).transpose()?;
            add(store, cx, list, false)?
        }
        "more" => {
            // "und erstelle einen Wecker …" is a new command, not one more entry
            let rest = cx.span("rest");
            if rest.len() > 9 || cx.utt.tokens.get(rest.start).is_some_and(|t| cx.list("sentence_start").contains(&t.norm)) {
                return Ok(None);
            }
            let Some(list) = All::of(store, cx)?.recent(cx) else { return Ok(None) };
            add(store, cx, Some(list), false)?
        }
        "guided" => {
            if let Some(question) = refused(cx, Does::End, &vec![false; cx.utt.len()]) {
                return Ok(Some(question));
            }
            cx.ask("add.list", json!({}));
            Reply::question(cx.msg("ask_list", &[]))
        }
        "add.list" => return which_list(store, cx),
        "add.items" | "add.more" => {
            if cx.utt.len() > 9 || cx.utt.tokens.first().is_some_and(|t| cx.list("sentence_start").contains(&t.norm)) {
                return Ok(None);
            }
            if cx.lang.dialog.is_done(&cx.utt.norm) {
                return Ok(Some(Reply::done(cx.msg("finished", &[]))));
            }
            add(store, cx, state_list, true)?
        }
        _ => return Ok(None),
    }))
}

/// The answer to "Auf welche Liste?".
fn which_list(store: &Access, cx: &mut Cx) -> Outcome<Option<Reply>> {
    let all = All::of(store, cx)?;
    let named = all.named(cx);
    // "Nicht auf die Einkaufsliste", "Ja" and "Beide": asked once more
    let any = cx.list("any_list").contains(&cx.utt.norm);
    // "Welche gibt es?"
    let asks = named.is_none() && !any && cx.utt.tokens.first().is_some_and(|t| cx.list("sentence_start").contains(&t.norm));
    let none = cx.lang.dialog.is_yes(&cx.utt.norm) || cx.list("not_a_list").contains(&cx.utt.norm) || asks;
    if none || (!any && denied::denies(cx, &vec![false; cx.utt.len()])) {
        if named.is_none() && !none {
            return Ok(Some(Reply::done(cx.msg("left_alone", &[]))));
        }
        let state = cx.state.clone();
        cx.ask("add.list", state);
        return Ok(Some(Reply::question(cx.msg("ask_list", &[]))));
    }
    let chosen = any.then(|| all.any(cx)).flatten().or(named);
    let Some(list) = chosen.or_else(|| cx.utt.tokens.last().map(|t| all.canonical(cx, &t.norm))) else { return Ok(None) };
    // the entries said before the question are put on the list that was just named
    let kept: Vec<String> = serde_json::from_value(cx.state["items"].clone()).unwrap_or_default();
    if !kept.is_empty() {
        return add_items(store, cx, Some(list), false, kept).map(Some);
    }
    cx.ask("add.items", json!({ "list": list }));
    Ok(Some(Reply::question(cx.msg("ask_items", &[("list", &list)]))))
}

/// Which words say what is to stay on a list. "Keep cups" is that only when it names an entry or ends like it ("… stays").
fn kept(all: &All, cx: &Cx) -> Vec<bool> {
    let (mut kept, words) = (denied::stays(cx), cx.utt.norms());
    let runs: Vec<_> = denied::parts(0..kept.len(), |i| i + 1 < kept.len() && kept[i] != kept[i + 1]);
    for run in runs {
        let said = &words[run.clone()];
        if named_in(all, None, said).is_empty() && !cx.expr("stays_on").is_some_and(|re| re.is_match(&said.join(" "))) {
            kept[run].fill(false);
        }
    }
    kept
}

/// The entries a sentence names: split at "und" and commas, without the list's name and the verbs around it.
fn said_items(all: &All, cx: &Cx, names_a_list: bool) -> Vec<String> {
    // "…, die Milch bleibt" says nothing about what comes on the list
    let mut skip: Vec<bool> = in_list_phrase(cx).iter().zip(kept(all, cx)).map(|(phrase, kept)| *phrase || kept).collect();
    // the target of the entry without the word "list": only when the sentence names no list
    if let Some(m) = cx.expr("target").filter(|_| !names_a_list).and_then(|re| re.find(&cx.utt.norm)) {
        skip[cx.utt.token_range(m.range())].fill(true);
    }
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

pub(super) fn add(store: &Access, cx: &mut Cx, list: Option<String>, guided: bool) -> Outcome<Reply> {
    let all = All::of(store, cx)?;
    let named = all.named(cx);
    let items = said_items(&all, cx, named.is_some());
    // "Setz Milch auf die Liste, nein, Brot": instead of the milk, or of something before it?
    if items.iter().skip(1).any(|item| cx.lang.dialog.is_no(&item.to_lowercase())) {
        return Ok(denied::ask_correction(cx));
    }
    if items.iter().any(|title| denied::may_deny(cx, title)) {
        // "Setz keine Eier auf die Liste": or is there a "not" in the name of the entry?
        let question = cx.msg("confirm_add", &[("items", &spoken(cx, &items))]);
        cx.ask("add.confirm", json!({ "items": items, "list": list.or(named), "guided": guided }));
        return Ok(Reply::question(question));
    }
    add_items(store, cx, list.or(named), guided, items)
}

/// `None` when the answer is neither yes nor no: then it is a new request, and the question is dropped.
fn add_confirmed(store: &Access, cx: &mut Cx) -> Outcome<Option<Reply>> {
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return Ok(denied::answered(cx));
    }
    let items = serde_json::from_value(cx.state["items"].clone()).unwrap_or_default();
    let list = cx.state["list"].as_str().map(str::to_string);
    let guided = cx.state["guided"].as_bool().unwrap_or(false);
    add_items(store, cx, list, guided, items).map(Some)
}

/// The entries are known (said in this sentence, or kept from the one that asked "which list?").
fn add_items(store: &Access, cx: &mut Cx, list: Option<String>, guided: bool, items: Vec<String>) -> Outcome<Reply> {
    if guided && items.is_empty() && cx.lang.dialog.is_yes(&cx.utt.norm) {
        let list = list.unwrap_or_default();
        cx.ask("add.items", json!({ "list": list }));
        return Ok(Reply::question(cx.msg("ask_items", &[("list", &list)])));
    }
    let all = All::of(store, cx)?;
    let Some(list) = list.or_else(|| all.implied(cx)) else {
        cx.ask("add.list", json!({ "items": items }));
        return Ok(Reply::question(cx.msg("ask_list", &[])));
    };
    if items.is_empty() {
        cx.ask("add.items", json!({ "list": list }));
        return Ok(Reply::question(cx.msg("ask_items", &[("list", &list)])));
    }
    let mut there: Vec<String> = all.open_on(&list).iter().map(|e| fold_name(&e.title)).collect();
    let (mut added, mut known) = (Vec::new(), Vec::new());
    for title in items {
        let title: String = title.chars().take(DICTATED).collect();
        let folded = fold_name(&title);
        if there.contains(&folded) {
            known.push(title);
        } else {
            there.push(folded);
            added.push(title);
        }
    }
    if !added.is_empty() {
        store.write(cx, |e| {
            let id = match list::find(e, &list)? {
                Some(list) => list.id,
                None => list::create(e, &list, "", Sort::default())?,
            };
            let contents: Vec<Content> = added.iter().map(|title| Content::titled(title)).collect();
            item::create_all(e, Target::AboveSections(&id), &contents).map(drop)
        })?;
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
    let now = All::of(store, cx)?;
    let items = now.open_on(&list);
    Ok(Reply::done(text).with_card(now.card(list, items)))
}
