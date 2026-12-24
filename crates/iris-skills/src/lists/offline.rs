//! The sentences about lists that need no language model: add (in one sentence, as "and also …", or guided), read, tick
//! off, remove, empty. The list talked about last is remembered for ten minutes, so "und noch Käse" and "lösche Milch"
//! need no name.

mod add;
mod emptying;
mod mark;
mod similar;

use super::{named, RECENT_MS};
use crate::denied;
use crate::workspace::{Access, Outcome};
use iris_core::text::capitalise;
use iris_core::{Card, Cx, Entry, EntryKind, Reply};
use iris_store::lists::list::{self, List};
use iris_store::lists::{contents, Content, Listing};
use iris_store::text::fold_name;
use std::collections::BTreeMap;

pub(super) fn handle(store: &Access, intent: &str, cx: &mut Cx) -> Outcome<Option<Reply>> {
    match intent {
        denied::UNSURE => Ok(denied::answered(cx)),
        "read" | "peek" => read(&All::of(store, cx)?, cx).map(Some),
        "read_all" => Ok(Some(read_all(&All::of(store, cx)?, cx))),
        "check" => mark::mark(store, cx, true),
        "remove" => mark::mark(store, cx, false),
        "remove.which" => similar::which(store, cx),
        "remove.confirm" => similar::answered(store, cx),
        "check_all" => mark::everything(store, cx, true),
        "clear" => mark::everything(store, cx, false),
        "clear.which" => emptying::which(store, cx),
        "clear.confirm" => emptying::confirmed(store, cx).map(Some),
        _ => add::handle(store, intent, cx),
    }
}

/// What a sentence may mean that matches `intent` and that no skill took.
pub(super) fn guess(store: &Access, intent: &str, cx: &mut Cx) -> Outcome<Option<Reply>> {
    if intent == "remove" { similar::guess(store, cx) } else { Ok(None) }
}

/// Everything on the lists as the cards and the matching of names know things.
struct All {
    lists: Vec<List>,
    /// The items of all lists, done or not, in the order each list shows them. `collection` is the name of the list.
    entries: Vec<Entry>,
    /// What to say of an item whose title is not all there is, by its id: "1,5 kg Mehl (Type 405)".
    said: BTreeMap<String, String>,
}

impl All {
    fn of(store: &Access, cx: &Cx) -> Outcome<Self> {
        let (zone, home) = (cx.now.time_zone(), cx.host.zone());
        let (lists, listings) = store.read(|r| {
            let lists = list::all(r)?;
            let listings = lists.iter().map(|list| contents(r, &list.id, zone, None)).collect::<iris_store::refusal::Result<Vec<_>>>()?;
            Ok((lists, listings))
        })?;
        let mut all = Self { lists, entries: Vec::new(), said: BTreeMap::new() };
        for Listing { list, items, sections } in listings {
            for line in items.into_iter().chain(sections.into_iter().flat_map(|(_, lines)| lines)) {
                let item = line.item;
                let said = said(cx, &item.content);
                if said != item.content.title {
                    all.said.insert(item.id.clone(), said);
                }
                let mut entry = Entry::new(item.id, EntryKind::ListItem, item.content.title, item.created_at, &home);
                entry.collection = list.name.clone();
                entry.pending = item.completed_at.is_none();
                all.entries.push(entry);
            }
        }
        Ok(all)
    }

    fn open(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.pending)
    }

    fn open_on(&self, list: &str) -> Vec<Entry> {
        self.open().filter(|e| e.collection == list).cloned().collect()
    }

    fn said<'a>(&'a self, entry: &'a Entry) -> &'a str {
        self.said.get(&entry.id).unwrap_or(&entry.title)
    }

    fn spoken(&self, cx: &Cx, entries: &[Entry]) -> String {
        spoken(cx, &entries.iter().map(|e| self.said(e).to_string()).collect::<Vec<_>>())
    }

    /// The entries as a card shows them, with how much of each.
    fn card(&self, title: String, entries: Vec<Entry>) -> Card {
        let shown = |e: Entry| Entry { title: self.said(&e).to_string(), ..e };
        Card::Entries { title, items: entries.into_iter().map(shown).collect() }
    }

    /// The names of the lists, the fullest first.
    fn names(&self) -> Vec<&str> {
        let mut lists: Vec<&List> = self.lists.iter().collect();
        lists.sort_by_key(|list| std::cmp::Reverse(list.total));
        lists.into_iter().map(|list| list.name.as_str()).collect()
    }

    /// The list for what was said, or a name for a new one: an alias, or the word itself.
    fn canonical(&self, cx: &Cx, stem: &str) -> String {
        if let Some(list) = named::fitting(cx, &self.lists, stem).first() {
            return list.name.clone();
        }
        cx.table("list_alias", stem).map_or_else(|| capitalise(stem), str::to_string)
    }

    /// The list the sentence names, if it names one.
    fn named(&self, cx: &Cx) -> Option<String> {
        let re = cx.expr("list_name")?;
        let mut stems = re.captures_iter(&cx.utt.norm).filter_map(|c| c.name("a").or_else(|| c.name("b")).map(|m| m.as_str().to_string()));
        stems.find(|stem| !cx.list("list_stop").contains(stem)).map(|stem| self.canonical(cx, &stem))
    }

    /// The list talked about last, as long as there still is one of that name.
    fn recent(&self, cx: &Cx) -> Option<String> {
        let name = fold_name(&cx.recall("list", RECENT_MS)?);
        self.lists.iter().find(|list| fold_name(&list.name) == name).map(|list| list.name.clone())
    }

    /// The list meant when none is named: the recent one, or the only one. Otherwise the user is asked.
    fn implied(&self, cx: &Cx) -> Option<String> {
        self.recent(cx).or_else(|| match self.lists.as_slice() {
            [one] => Some(one.name.clone()),
            _ => None,
        })
    }
}

/// How much, of what, and the remark.
fn said(cx: &Cx, content: &Content) -> String {
    let mut said = content.title.clone();
    let quantity = content.quantity.map(|quantity| quantity.to_string().replace('.', &cx.msg("decimal", &[])));
    let amount: Vec<&str> = quantity.as_deref().into_iter().chain(Some(content.unit.as_str()).filter(|unit| !unit.is_empty())).collect();
    if !amount.is_empty() {
        said = cx.msg("with_amount", &[("amount", &amount.join(" ")), ("item", &said)]);
    }
    if !content.remark.is_empty() {
        said = cx.msg("with_remark", &[("remark", &content.remark), ("item", &said)]);
    }
    said
}

/// "Milch, Eier und Brot"
pub(super) fn spoken(cx: &Cx, titles: &[String]) -> String {
    match titles {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} {} {last}", head.join(", "), cx.lang.format.list_and),
    }
}

/// Which words of the sentence name a list.
fn in_list_phrase(cx: &Cx) -> Vec<bool> {
    let mut hit = vec![false; cx.utt.len()];
    for m in cx.expr("list_phrase").into_iter().flat_map(|re| re.find_iter(&cx.utt.norm)) {
        hit[cx.utt.token_range(m.range())].fill(true);
    }
    hit
}

/// Says what is open on the list that is named, or else on the recent one or the fullest.
fn read(all: &All, cx: &mut Cx) -> Outcome<Reply> {
    let Some(list) = all.named(cx).or_else(|| all.recent(cx)).or_else(|| all.names().first().map(|name| name.to_string())) else {
        return Ok(Reply::done(cx.msg("no_lists", &[])));
    };
    cx.remember("list", &list);
    let items = all.open_on(&list);
    if items.is_empty() {
        return Ok(Reply::done(cx.msg("empty", &[("list", &list)])));
    }
    let said = cx.messages.plural("read", items.len() as i64, &[("list", &list), ("items", &all.spoken(cx, &items))]);
    Ok(Reply::done(said).with_card(all.card(list, items)))
}

/// Every list with what is open on it.
fn read_all(all: &All, cx: &Cx) -> Reply {
    let items: Vec<Entry> = all.open().cloned().collect();
    if items.is_empty() {
        return Reply::done(cx.msg(if all.lists.is_empty() { "no_lists" } else { "all_empty" }, &[]));
    }
    let line = |list: &str| {
        let items = all.open_on(list);
        (!items.is_empty()).then(|| cx.msg("read_all_line", &[("list", list), ("items", &all.spoken(cx, &items))]))
    };
    let lines: Vec<String> = all.names().into_iter().filter_map(line).collect();
    Reply::done(lines.join(" ")).with_card(all.card(cx.msg("card_title", &[]), items))
}
