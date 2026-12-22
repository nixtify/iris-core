//! The orders a list can have.

use super::item::Item;
use crate::text::natural_key;
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use std::cmp::Reverse;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortBy {
    /// The order a person gave by hand.
    #[default]
    Manual,
    /// What is due first; on one day the times before what is due at some time of the day.
    Due,
    /// The most important first.
    Priority,
    Title,
    /// The oldest first.
    Created,
}

const SORTS: [(SortBy, &str); 5] = [
    (SortBy::Manual, "manual"),
    (SortBy::Due, "due"),
    (SortBy::Priority, "priority"),
    (SortBy::Title, "title"),
    (SortBy::Created, "created"),
];

impl SortBy {
    /// Its name in the store and in the arguments of a tool.
    pub fn name(self) -> &'static str {
        SORTS.iter().find(|(by, _)| *by == self).map(|(_, name)| *name).expect("every order has a name")
    }

    pub fn from_name(name: &str) -> Option<Self> {
        SORTS.iter().find(|(_, n)| *n == name).map(|(by, _)| *by)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sort {
    pub by: SortBy,
    /// The other way around. Items without a due date or a priority stay at the end.
    pub desc: bool,
}

/// Sorts items, which come in their manual order; that decides where `sort` finds no difference. `zone` is where the
/// person is: it says on which day a time in another zone falls.
pub(super) fn arrange(items: &mut Vec<Item>, sort: Sort, zone: &TimeZone) {
    match sort.by {
        SortBy::Manual if sort.desc => items.reverse(),
        SortBy::Manual => {}
        SortBy::Due => by_key(items, sort.desc, |item| moment(item, zone)),
        SortBy::Priority => by_key(items, sort.desc, |item| (item.content.priority > 0).then_some(Reverse(item.content.priority))),
        SortBy::Title => by_key(items, sort.desc, |item| Some(natural_key(&item.content.title))),
        SortBy::Created => by_key(items, sort.desc, |item| Some(item.created_at)),
    }
}

/// Items without a key go to the end, whatever the direction.
fn by_key<K: Ord>(items: &mut Vec<Item>, desc: bool, key: impl Fn(&Item) -> Option<K>) {
    let mut keyed: Vec<(Option<K>, Item)> = items.drain(..).map(|item| (key(&item), item)).collect();
    keyed.sort_by(|(a, _), (b, _)| match (a, b) {
        (Some(a), Some(b)) if desc => b.cmp(a),
        (Some(a), Some(b)) => a.cmp(b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    });
    items.extend(keyed.into_iter().map(|(_, item)| item));
}

/// The day and the time an item is due for a person in `zone`. No time comes after every time.
fn moment(item: &Item, zone: &TimeZone) -> Option<(Date, bool, Time)> {
    let due = item.content.due.as_ref()?;
    let date: Date = due.date.parse().ok()?;
    let Some(at) = &due.time else { return Some((date, true, Time::midnight())) };
    let there = date.to_datetime(at.time.parse().ok()?);
    // a zone this device does not know: the time as it was written is the best there is
    let here = TimeZone::get(&at.zone).and_then(|from| there.to_zoned(from)).map_or(there, |z| z.with_time_zone(zone.clone()).datetime());
    Some((here.date(), false, here.time()))
}
