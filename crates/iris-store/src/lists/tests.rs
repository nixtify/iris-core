//! What the tests share: a workspace with a clock they set, and short ways to change and look.

mod fields;
mod hits;
mod import;
mod items;
mod listing;
mod lists;
mod moves;
mod overdue;
mod places;
mod search;

use super::*;
use crate::refusal::{Error, Refusal, Result};
use crate::workspace::{Edit, Origin, Reader, Row, Slot, Table};
use crate::Workspace;
use jiff::tz::TimeZone;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

const START: i64 = 1_800_000_000_000;

struct Fixture {
    ws: Workspace,
    now: Arc<AtomicI64>,
}

fn fixture() -> Fixture {
    let now = Arc::new(AtomicI64::new(START));
    let clock = now.clone();
    Fixture { ws: Workspace::in_memory().unwrap().with_clock(move || clock.load(Ordering::Relaxed)), now }
}

impl Fixture {
    /// One change as a step of its own, a second after the one before; the id of the step and what came out.
    fn step<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> (String, Result<T>) {
        self.now.fetch_add(1_000, Ordering::Relaxed);
        let step = self.ws.begin_step(Origin::Agent, None, "").unwrap();
        let out = self.ws.try_edit(&step, f);
        self.ws.end_step(&step).unwrap();
        (step, out)
    }

    fn change<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> T {
        self.step(f).1.unwrap()
    }

    fn look<T>(&self, f: impl FnOnce(&Reader) -> Result<T>) -> T {
        self.ws.try_read(f).unwrap()
    }

    /// Runs `f`, takes the step back and checks that everything is as before.
    fn undone<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) {
        let before = self.everything();
        let (step, out) = self.step(f);
        assert!(out.is_ok());
        assert_ne!(self.everything(), before);
        self.ws.undo(&step).unwrap();
        assert_eq!(self.everything(), before);
    }

    /// Runs `f` and checks that it is refused and changes nothing.
    fn refused<T: std::fmt::Debug>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> Refusal {
        let before = self.everything();
        let refusal = match self.step(f).1 {
            Err(Error::Refused(refusal)) => refusal,
            other => panic!("not refused: {other:?}"),
        };
        assert_eq!(self.everything(), before);
        refusal
    }

    /// Every row of the lists and what belongs to them.
    fn everything(&self) -> Vec<Row> {
        self.look(|r| {
            let mut rows = Vec::new();
            for table in [Table::List, Table::Section, Table::Place, Table::Tag, Table::Task] {
                for id in r.rows(&format!("SELECT id FROM {} ORDER BY id", table.name()), [], |r| r.get::<_, String>(0))? {
                    rows.push(r.need(table, &id)?);
                }
            }
            Ok(rows)
        })
    }

    fn list(&self, name: &str) -> String {
        self.change(|e| list::create(e, name, "", Sort::default()))
    }

    fn section(&self, list: &str, name: &str) -> String {
        self.change(|e| section::create(e, list, name))
    }

    fn item(&self, target: Target, title: &str) -> String {
        self.change(|e| item::create(e, target, &Content::titled(title)))
    }

    fn get(&self, id: &str) -> Item {
        self.look(|r| item::get(r, id))
    }

    fn contents(&self, list: &str) -> Listing {
        self.look(|r| contents(r, list, &TimeZone::UTC, None))
    }

    /// A list as text: a line for every section and item, a dash for every level, an x for what is done.
    fn picture(&self, list: &str) -> Vec<String> {
        let line = |line: &Line| {
            let done = if line.item.completed_at.is_some() { "x " } else { "" };
            format!("{} {done}{}", "-".repeat(line.depth + 1), line.item.content.title)
        };
        let Listing { items, sections, .. } = self.contents(list);
        let below = |(section, lines): &(Section, Vec<Line>)| [section.name.clone()].into_iter().chain(lines.iter().map(line)).collect::<Vec<_>>();
        items.iter().map(line).chain(sections.iter().flat_map(below)).collect()
    }
}

fn titles(items: &[Item]) -> Vec<&str> {
    items.iter().map(|item| item.content.title.as_str()).collect()
}
