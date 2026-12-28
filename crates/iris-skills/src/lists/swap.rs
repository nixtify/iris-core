//! One entry in the place of another: "Ersetz Milch durch Hafermilch", "Hafermilch statt Milch".

use super::names::named_in;
use super::{add, edit_item, in_list_phrase, named, open, refers_to_a_list};
use crate::denied::{self, refused, Does};
use crate::{join, strip};
use iris_core::{Cx, Entry, Reply};

/// `None` when what is to go is on no list and the sentence names none either: "Ersetz den Timer durch einen Wecker".
pub(super) fn swap(cx: &mut Cx) -> Option<Reply> {
    let old = words(cx, "old");
    let said: Vec<&str> = old.iter().map(|i| cx.utt.tokens[*i].norm.as_str()).collect();
    let mut hits = named_in(cx, named(cx).as_ref(), &said);
    // "Ersetz den Milchreis …" with only "Milch" on the list
    hits.retain(|e| e.title.split_whitespace().count() == said.len());
    let Some(entry) = hits.first().cloned() else {
        // "Setz Hafermilch statt normaler Milch auf die Liste": nothing to replace, so it is an entry as it was said
        if cx.span("new").start < cx.span("old").start && named(cx).is_some() {
            return Some(add(cx, None, false));
        }
        return refers_to_a_list(cx).then(|| Reply::failed(cx.msg("not_found", &[])));
    };
    let new = words(cx, "new");
    let mut of_name = in_list_phrase(cx);
    denied::mark_phrase(cx.utt, &entry.title, &mut of_name);
    if let Some(reply) = refused(cx, Does::End, &of_name) {
        return Some(reply);
    }
    if new.is_empty() {
        return Some(Reply::failed(cx.msg("not_found", &[])));
    }
    // "… durch Hafermilch und Käse", "… und Brot durch Brötchen": where the new entry ends is not told
    let separators = cx.list("separators");
    let joins = |i: &usize| separators.contains(&cx.utt.tokens[*i].norm) || cx.list("choice").contains(&cx.utt.tokens[*i].norm);
    if new.iter().any(joins) || new[..new.len() - 1].iter().any(|i| cx.utt.tokens[*i].sep) {
        return Some(Reply::failed(cx.msg("swap_one", &[])));
    }
    // "… durch etwas anderes" names none
    let said: Vec<&str> = cx.span("new").map(|i| cx.utt.tokens[i].norm.as_str()).collect();
    if cx.list("placeholder").contains(&said.join(" ")) {
        return Some(Reply::failed(cx.msg("swap_one", &[])));
    }
    let title = cx.rewrite(&join(cx.utt, &new));
    // what takes its place may be there already: then only the old one goes
    let there = open(cx).into_iter().find(|e| e.collection == entry.collection && e.id != entry.id && e.title.to_lowercase() == title.to_lowercase());
    if let Some(there) = there {
        cx.store.delete(&there.id);
    }
    Some(edit_item(cx, Some(entry.collection.clone()), &entry.title, |e| Entry { title, ..e }))
}

/// The words of a part of the sentence, without the list's name and the small words around the entry.
fn words(cx: &Cx, slot: &str) -> Vec<usize> {
    let phrase = in_list_phrase(cx);
    let part = cx.span(slot).filter(|i| !phrase[*i]).collect();
    strip(cx.utt, part, cx.list("drop"), cx.list("article"), cx.list("trail"))
}
