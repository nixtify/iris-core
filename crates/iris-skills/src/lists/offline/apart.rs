//! Items of the same title: whether they are the same to the user, and what a question can tell them apart by, because
//! "Milch und Milch" is none that anybody could answer.

use crate::workspace::{Access, Outcome};
use iris_core::{time, Cx, Entry, Utterance};
use iris_store::lists::{item, section_of, Item};
use iris_store::refusal::Result;
use iris_store::tags::{self, Owner};
use iris_store::text::fold_name;
use iris_store::workspace::Reader;
use jiff::civil::Date;

/// How much of a description stands in a question.
const DESCRIBED: usize = 40;
/// A word may have this much of an ending behind it: "die laktosefreie".
const ENDING: usize = 2;
/// Shorter words have to be said as they are.
const STEM: usize = 4;

/// An entry with all there is to it beside its title.
pub(super) struct Told {
    pub entry: Entry,
    amount: String,
    /// The remark, the section, the list, the day it is due and how the description begins, empty for what it has not.
    details: [String; 5],
    /// Stands for everything the user could care about, also what is below it.
    all: String,
}

pub(super) fn told(store: &Access, cx: &Cx, entries: &[Entry]) -> Outcome<Vec<Told>> {
    store.read(cx, |r| entries.iter().map(|entry| one(r, cx, entry)).collect())
}

fn one(r: &Reader, cx: &Cx, entry: &Entry) -> Result<Told> {
    let item = item::get(r, &entry.id)?;
    let section = section_of(r, &entry.id)?.map(|section| section.name).unwrap_or_default();
    let below = item::below(r, &entry.id)?.iter().map(|id| whole(r, &item::get(r, id)?)).collect::<Result<Vec<_>>>()?;
    let all = format!("{:?}", (&entry.collection, &section, whole(r, &item)?, below));
    let content = item.content;
    let line = content.description.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    let described = line.chars().take(DESCRIBED).collect();
    let details = [content.remark.clone(), section, entry.collection.clone(), due(cx, &content).unwrap_or_default(), described];
    Ok(Told { entry: entry.clone(), amount: super::card::amount(cx, &content), details, all })
}

/// An item without its place.
fn whole(r: &Reader, item: &Item) -> Result<String> {
    let tags: Vec<String> = tags::of(r, Owner::Task, &item.id)?.into_iter().map(|tag| tag.name).collect();
    Ok(format!("{:?}", (&item.content, item.completed_at.is_some(), tags)))
}

fn due(cx: &Cx, content: &iris_store::lists::Content) -> Option<String> {
    let due = content.due.as_ref()?;
    let clock = due.time.as_ref().map_or("12:00", |at| at.time.as_str());
    let zone = due.time.as_ref().map_or_else(|| Some(cx.now.time_zone().clone()), |at| jiff::tz::TimeZone::get(&at.zone).ok())?;
    let at = due.date.parse::<Date>().ok()?.to_datetime(clock.parse().ok()?).to_zoned(zone).ok()?;
    Some(time::describe(at.timestamp(), &cx.now, cx.lang, due.time.is_none()))
}

/// Those with the title of `one`, itself included.
fn namesakes<'a>(told: &'a [Told], one: &'a Told) -> impl Iterator<Item = &'a Told> {
    let title = fold_name(&one.entry.title);
    told.iter().filter(move |other| fold_name(&other.entry.title) == title)
}

/// Whether nothing is lost when one goes for another: those of the same title are the same in everything.
pub(super) fn alike(told: &[Told]) -> bool {
    told.iter().all(|one| namesakes(told, one).all(|other| other.all == one.all))
}

/// What to call each in a question: its title, and for those of the same title what is not the same about them.
pub(super) fn labels(cx: &Cx, told: &[Told]) -> Vec<String> {
    let label = |one: &Told| {
        let differs = |of: &dyn Fn(&Told) -> &str| namesakes(told, one).any(|other| of(other) != of(one));
        let mut label = one.entry.title.clone();
        if !one.amount.is_empty() && differs(&|t| &t.amount) {
            label = cx.msg("with_amount", &[("amount", &one.amount), ("item", &label)]);
        }
        let details: Vec<&str> = (0..one.details.len()).filter(|&at| !one.details[at].is_empty() && differs(&|t| &t.details[at])).map(|at| one.details[at].as_str()).collect();
        if details.is_empty() { label } else { cx.msg("with_remark", &[("remark", &details.join(", ")), ("item", &label)]) }
    };
    told.iter().map(label).collect()
}

/// The entries of a question that `words` can only mean: every word is in the title, the amount or a detail.
pub(super) fn meant<'a>(told: &'a [Told], words: &[String]) -> Vec<&'a Told> {
    let fits = |one: &&Told| {
        let known = Utterance::words(&format!("{} {} {}", one.entry.title, one.amount, one.details.join(" ")));
        words.iter().all(|word| known.iter().any(|known| same(word, known)))
    };
    if words.is_empty() { Vec::new() } else { told.iter().filter(fits).collect() }
}

fn same(said: &str, known: &str) -> bool {
    let ending = said.strip_prefix(known).map(|rest| rest.chars().count());
    ending.is_some_and(|ending| ending == 0 || ending <= ENDING && known.chars().count() >= STEM)
}
