//! What the phone draws of a list beside the words.

use crate::workspace::{Access, Outcome};
use iris_core::{Card, Cx, Entry, EntryKind};
use iris_store::lists::{contents, list, Content, Listing};

/// The items of a list in the order it shows them, each with what to say of it: "1,5 kg Mehl (Type 405)". The
/// `collection` is the name of the list.
pub(super) fn entries(listing: Listing, home: &str, cx: &Cx) -> Vec<(Entry, String)> {
    let Listing { list, items, sections } = listing;
    let lines = items.into_iter().chain(sections.into_iter().flat_map(|(_, lines)| lines));
    let entry = |item: iris_store::lists::Item| {
        let said = said(cx, &item.content);
        let mut entry = Entry::new(item.id, EntryKind::ListItem, item.content.title, item.created_at, home);
        entry.collection = list.name.clone();
        entry.pending = item.completed_at.is_none();
        (entry, said)
    };
    lines.map(|line| entry(line.item)).collect()
}

/// The list called `name` as it is now, with what is done on it only where that was asked for. None when nothing is left
/// to draw.
pub(super) fn of_list(store: &Access, name: &str, done: bool, cx: &Cx) -> Outcome<Option<Card>> {
    let listing = store.read(cx, |r| match list::find(r, name)? {
        Some(list) => contents(r, &list.id, cx.now.time_zone(), None).map(Some),
        None => Ok(None),
    })?;
    let Some(listing) = listing else { return Ok(None) };
    let title = listing.list.name.clone();
    let shown = entries(listing, &cx.host.zone(), cx).into_iter().filter(|(entry, _)| done || entry.pending);
    let items: Vec<Entry> = shown.map(|(entry, title)| Entry { title, ..entry }).collect();
    Ok((!items.is_empty()).then_some(Card::Entries { title, items }))
}

/// How much, of what, and the remark.
pub(super) fn said(cx: &Cx, content: &Content) -> String {
    let (mut said, amount) = (content.title.clone(), amount(cx, content));
    if !amount.is_empty() {
        said = cx.msg("with_amount", &[("amount", &amount), ("item", &said)]);
    }
    if !content.remark.is_empty() {
        said = cx.msg("with_remark", &[("remark", &content.remark), ("item", &said)]);
    }
    said
}

/// "1,5 kg", empty when nothing is said about it.
pub(super) fn amount(cx: &Cx, content: &Content) -> String {
    let quantity = content.quantity.map(|quantity| quantity.to_string().replace('.', &cx.msg("decimal", &[])));
    let amount: Vec<&str> = quantity.as_deref().into_iter().chain(Some(content.unit.as_str()).filter(|unit| !unit.is_empty())).collect();
    amount.join(" ")
}
