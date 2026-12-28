//! Which list or section a name means. A list is named by what is on it: "Einkaufsliste", "Einkaufszettel" and "Liste
//! Einkauf" are the list "Einkauf", and the other way around. Names that differ in more are different lists; nothing is
//! guessed.

use crate::meant;
use crate::workspace::{Access, No, Outcome};
use iris_core::Cx;
use iris_store::lists::list::{self, List};
use iris_store::lists::section::{self, Section};
use iris_store::text::fold_name;
use serde_json::json;

/// What two names of one list have in common.
pub(super) fn key(cx: &Cx, name: &str) -> String {
    let folded = fold_name(name.trim());
    let mut stem = folded.as_str();
    for word in cx.list("list_words") {
        let rest = stem.strip_prefix(word.as_str()).filter(|rest| rest.starts_with(' ')).or_else(|| stem.strip_suffix(word.as_str()));
        if let Some(rest) = rest.map(|rest| rest.trim_matches([' ', '-'])).filter(|rest| !rest.is_empty()) {
            stem = rest;
            break;
        }
    }
    let stem = cx.table("list_alias", stem).map_or_else(|| stem.to_string(), fold_name);
    match stem.trim_end_matches('s') {
        "" => stem,
        short => short.to_string(),
    }
}

/// The lists that `name` can mean: the one that is called so, or else those with the same [`key`].
pub(super) fn fitting<'a>(cx: &Cx, lists: &'a [List], name: &str) -> Vec<&'a List> {
    let folded = fold_name(name.trim());
    if let Some(list) = lists.iter().find(|list| fold_name(&list.name) == folded) {
        return vec![list];
    }
    let wanted = key(cx, name);
    lists.iter().filter(|list| key(cx, &list.name) == wanted).collect()
}

/// The one list called `name`, `None` when there is none yet.
pub(super) fn known(store: &Access, cx: &Cx, name: &str, field: &str) -> Outcome<Option<List>> {
    let lists = store.read(cx, list::all)?;
    match fitting(cx, &lists, name).as_slice() {
        [] => Ok(None),
        [one] => Ok(Some((*one).clone())),
        several => Err(ambiguous(several, field)),
    }
}

/// The one list called `name`, or the only one with `name` in its name ("Einkauf" for "Einkauf Rewe"). A refusal names
/// the lists there are.
pub(super) fn existing(store: &Access, cx: &Cx, name: &str, field: &str) -> Outcome<List> {
    let lists = store.read(cx, list::all)?;
    let mut fits = fitting(cx, &lists, name);
    if fits.is_empty() {
        let part = key(cx, name);
        fits = lists.iter().filter(|list| key(cx, &list.name).contains(&part)).collect();
    }
    match fits.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(No::new("not_found", crate::data::with(json!({"at": field, "value": name}), meant::offer("lists", &lists, |list| json!(list.name))))),
        several => Err(ambiguous(several, field)),
    }
}

fn ambiguous(lists: &[&List], field: &str) -> No {
    No::new("ambiguous", crate::data::with(json!({"at": field}), meant::offer("choices", lists, |list| json!(list.name))))
}

/// The section called `name` in `list`. A refusal names the sections there are; none is made by the way.
pub(super) fn section_in(store: &Access, cx: &Cx, list: &List, name: &str, field: &str) -> Outcome<Section> {
    if let Some(section) = store.read(cx, |r| section::find(r, &list.id, name))? {
        return Ok(section);
    }
    let sections = store.read(cx, |r| section::all(r, &list.id))?;
    let offered = meant::offer("sections", &sections, |section| json!(section.name));
    Err(No::new("not_found", crate::data::with(json!({"at": field, "value": name, "list": list.name}), offered)))
}
