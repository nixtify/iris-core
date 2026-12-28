//! The sentences about lists that need no language model: add (in one sentence, as "and also …", or guided), read, tick
//! off, remove, empty. The list talked about last is remembered for ten minutes, so "und noch Käse" and "lösche Milch"
//! need no name.

mod add;
mod apart;
mod emptying;
mod mark;
mod names;
mod similar;
mod still;
mod swap;

use super::{card, named, RECENT_MS};
use crate::denied;
use crate::workspace::{Access, Outcome};
use iris_core::text::capitalise;
use iris_core::{Card, Cx, Entry, Reply, Utterance};
use iris_store::lists::list::{self, List};
use iris_store::lists::contents;
use iris_store::text::fold_name;
use std::collections::BTreeMap;
use std::ops::Range;

pub(super) fn handle(store: &Access, intent: &str, cx: &mut Cx) -> Outcome<Option<Reply>> {
    match intent {
        denied::UNSURE => Ok(denied::answered(cx)),
        "add" | "there" | "off" | "put" | "check" | "remove" | "check_all" | "clear" if still::asks(cx) => Ok(still::told(&All::of(store, cx)?, cx)),
        "off" | "check" | "remove" | "check_all" | "clear" if still::later(&All::of(store, cx)?, cx) => Ok(Some(Reply::failed(cx.lang.messages.get("not_later", &[])))),
        "swap" => swap::swap(store, cx),
        "read" | "peek" => read(&All::of(store, cx)?, cx).map(Some),
        "read_all" => Ok(Some(read_all(&All::of(store, cx)?, cx))),
        "check" => mark::mark(store, cx, true),
        "remove" => mark::mark(store, cx, false),
        // "Brot von der Einkaufsliste": without a verb it is asked about
        "off" => similar::ask(store, &All::of(store, cx)?, cx),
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
    if intent == "remove" && !still::asks(cx) { similar::guess(store, cx) } else { Ok(None) }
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
        let (lists, listings) = store.read(cx, |r| {
            let lists = list::all(r)?;
            let listings = lists.iter().map(|list| contents(r, &list.id, zone, None)).collect::<iris_store::refusal::Result<Vec<_>>>()?;
            Ok((lists, listings))
        })?;
        let mut all = Self { lists, entries: Vec::new(), said: BTreeMap::new() };
        for listing in listings {
            for (entry, said) in card::entries(listing, &home, cx) {
                if said != entry.title {
                    all.said.insert(entry.id.clone(), said);
                }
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

    /// The list the sentence names, if it names one. One that is called just as it was said goes before one that only means
    /// the same, for whoever has an "Einkaufszettel" and an "Einkaufsliste".
    fn named(&self, cx: &Cx) -> Option<String> {
        if let Some(list) = self.lists.iter().find(|list| called(cx, &list.name)) {
            return Some(list.name.clone());
        }
        let re = cx.expr("list_name")?;
        let own = |c: &regex::Captures| c.name("b").is_none_or(|b| !begins_anew(cx, cx.utt.token_range(b.range()).start));
        let mut stems = re.captures_iter(&cx.utt.norm).filter(own).filter_map(|c| c.name("a").or_else(|| c.name("b")).map(|m| m.as_str().to_string()));
        stems.find(|stem| !cx.list("list_stop").contains(stem)).map(|stem| self.canonical(cx, &stem))
    }

    /// The list talked about last, as long as there still is one of that name.
    fn recent(&self, cx: &Cx) -> Option<String> {
        let name = fold_name(&cx.recall("list", RECENT_MS)?);
        self.lists.iter().find(|list| fold_name(&list.name) == name).map(|list| list.name.clone())
    }

    /// The list for "Ist egal": the usual one, unless there are others only. Then the fullest.
    fn any(&self, cx: &Cx) -> Option<String> {
        let usual = cx.table("defaults", "list").map(|name| self.canonical(cx, &name.to_lowercase()));
        let there = |name: &String| self.lists.is_empty() || self.lists.iter().any(|list| list.name == *name);
        usual.filter(there).or_else(|| self.names().first().map(|name| name.to_string()))
    }

    /// The list meant when none is named: the recent one, or the only one. Otherwise the user is asked.
    fn implied(&self, cx: &Cx) -> Option<String> {
        self.recent(cx).or_else(|| match self.lists.as_slice() {
            [one] => Some(one.name.clone()),
            _ => None,
        })
    }
}

/// "Milch, Eier und Brot"
pub(super) fn spoken(cx: &Cx, titles: &[String]) -> String {
    match titles {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} {} {last}", head.join(", "), cx.lang.format.list_and),
    }
}

/// Whether the word at `i` is no name of the list in front of it: "auf die Liste, Eier", "auf die Liste keine Eier".
fn begins_anew(cx: &Cx, i: usize) -> bool {
    i > 0 && (cx.utt.tokens[i - 1].sep || cx.lang.negation.word.0.is_match(&cx.utt.tokens[i].norm))
}

/// Where the sentence names a list.
fn list_phrases(cx: &Cx) -> Vec<Range<usize>> {
    let found = cx.expr("list_phrase").into_iter().flat_map(|re| re.find_iter(&cx.utt.norm));
    let phrases = found.map(|m| cx.utt.token_range(m.range()));
    let without_the_next = |p: Range<usize>| if p.end - 1 > p.start && begins_anew(cx, p.end - 1) { p.start..p.end - 1 } else { p };
    phrases.map(without_the_next).collect()
}

/// Whether what names a list in the sentence ends in all of `name`, and that is more than the word "Liste".
fn called(cx: &Cx, name: &str) -> bool {
    let name = Utterance::words(name);
    let of_its_own = name.iter().any(|word| !cx.list("list_words").contains(word));
    let ends_so = |phrase: Range<usize>| phrase.len() >= name.len() && cx.utt.tokens[phrase.end - name.len()..phrase.end].iter().zip(&name).all(|(token, word)| token.norm == *word);
    of_its_own && list_phrases(cx).into_iter().any(ends_so)
}

/// Which words of the sentence name a list.
fn in_list_phrase(cx: &Cx) -> Vec<bool> {
    let mut hit = vec![false; cx.utt.len()];
    list_phrases(cx).into_iter().for_each(|phrase| hit[phrase].fill(true));
    hit
}

/// Says what is open on the list that is named, or else on the recent one or the fullest.
fn read(all: &All, cx: &mut Cx) -> Outcome<Reply> {
    let list = all.named(cx).or_else(|| all.recent(cx)).or_else(|| all.names().first().map(|name| name.to_string()));
    Ok(show(all, cx, list))
}

/// Says what is open on the list.
fn show(all: &All, cx: &mut Cx, list: Option<String>) -> Reply {
    let Some(list) = list else { return Reply::done(cx.msg("no_lists", &[])) };
    cx.remember("list", &list);
    let items = all.open_on(&list);
    if items.is_empty() {
        return Reply::done(cx.msg("empty", &[("list", &list)]));
    }
    let said = cx.messages.plural("read", items.len() as i64, &[("list", &list), ("items", &all.spoken(cx, &items))]);
    Reply::done(said).with_card(all.card(list, items))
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
