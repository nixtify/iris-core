//! One entry in the place of another: "Ersetz Milch durch Hafermilch", "Hafermilch statt Milch".

use super::add::{add, DICTATED};
use super::mark::{really, refers_to_a_list};
use super::names::named_in;
use super::{in_list_phrase, All};
use crate::denied::{self, refused, Does};
use crate::lists::delete::{keys, those};
use crate::workspace::{Access, Outcome};
use crate::{join, strip};
use iris_core::{Cx, Reply};
use iris_store::lists::item;
use iris_store::text::fold_name;

/// `None` when what is to go is on no list and the sentence names none either: "Ersetz den Timer durch einen Wecker".
pub(super) fn swap(store: &Access, cx: &mut Cx) -> Outcome<Option<Reply>> {
    let all = All::of(store, cx)?;
    let old = words(cx, "old");
    let said: Vec<&str> = old.iter().map(|i| cx.utt.tokens[*i].norm.as_str()).collect();
    let mut hits = named_in(&all, all.named(cx).as_ref(), &said);
    // "Ersetz den Milchreis …" with only "Milch" on the list
    hits.retain(|e| e.title.split_whitespace().count() == said.len());
    let Some(entry) = hits.first().cloned() else {
        // "Setz Hafermilch statt normaler Milch auf die Liste": nothing to replace, so it is an entry as it was said
        if cx.span("new").start < cx.span("old").start && all.named(cx).is_some() {
            return add(store, cx, None, false).map(Some);
        }
        return Ok(refers_to_a_list(&all, cx).then(|| Reply::failed(cx.msg("not_found", &[]))));
    };
    let new = words(cx, "new");
    let mut of_name = in_list_phrase(cx);
    denied::mark_phrase(cx.utt, &entry.title, &mut of_name);
    if let Some(reply) = refused(cx, Does::End, &of_name) {
        return Ok(Some(reply));
    }
    if new.is_empty() {
        return Ok(Some(Reply::failed(cx.msg("not_found", &[]))));
    }
    // "… durch Hafermilch und Käse", "… und Brot durch Brötchen": where the new entry ends is not told
    let separators = cx.list("separators");
    let joins = |i: &usize| separators.contains(&cx.utt.tokens[*i].norm) || cx.list("choice").contains(&cx.utt.tokens[*i].norm);
    if new.iter().any(joins) || new[..new.len() - 1].iter().any(|i| cx.utt.tokens[*i].sep) {
        return Ok(Some(Reply::failed(cx.msg("swap_one", &[]))));
    }
    // "… durch etwas anderes" names none
    let said: Vec<&str> = cx.span("new").map(|i| cx.utt.tokens[i].norm.as_str()).collect();
    if cx.list("placeholder").contains(&said.join(" ")) {
        return Ok(Some(Reply::failed(cx.msg("swap_one", &[]))));
    }
    // two of one name on the list: which of them is not said
    if hits.iter().filter(|e| e.collection == entry.collection).count() > 1 {
        return Ok(Some(Reply::failed(cx.lang.messages.get("action_unclear", &[]))));
    }
    let title: String = cx.rewrite(&join(cx.utt, &new)).chars().take(DICTATED).collect();
    let folded = fold_name(&title);
    let there: Vec<String> = all.open_on(&entry.collection).into_iter().filter(|e| e.id != entry.id && fold_name(&e.title) == folded).map(|e| e.id).collect();
    cx.remember("list", &entry.collection);
    // what takes its place is there already: then only the old one goes, and is asked about when something lies below it
    if !there.is_empty() {
        // with what takes its place among them, a yes would delete that too
        let below = store.read(cx, |r| item::below(r, &entry.id))?;
        if there.iter().any(|id| below.contains(id)) {
            return Ok(Some(Reply::failed(cx.msg("swap_below", &[("item", &title), ("old", &entry.title)]))));
        }
        let (asked, count) = keys(store, cx, std::iter::once(&entry.id))?;
        if count > 1 {
            return Ok(Some(really(cx, std::slice::from_ref(&entry.title), &asked, count)));
        }
        those(store, cx, &asked)?;
    } else {
        store.write(cx, |e| item::update(e, &entry.id, |content| content.title = title.clone()))?;
    }
    Ok(Some(Reply::done(cx.msg("renamed", &[("old", &entry.title), ("item", &title), ("list", &entry.collection)]))))
}

/// The words of a part of the sentence, without the list's name and the small words around the entry.
fn words(cx: &Cx, slot: &str) -> Vec<usize> {
    let phrase = in_list_phrase(cx);
    let part = cx.span(slot).filter(|i| !phrase[*i]).collect();
    strip(cx.utt, part, cx.list("drop"), cx.list("article"), cx.list("trail"))
}
