//! What the tests share: a workspace in Berlin with a clock they set, a list with an item, and short ways to change and
//! look.

mod at_once;
mod drafts;
mod fields;
mod import;
mod items;
mod random;
mod ring;

use super::*;
use crate::lists::{self, item, Due, DueTime, Target};
use crate::refusal::Error;
use crate::workspace::Origin;
use crate::Workspace;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::Timestamp;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use tempfile::TempDir;

const BERLIN: &str = "Europe/Berlin";

/// A moment as the clocks in Berlin show it.
fn berlin(at: &str) -> i64 {
    let at: DateTime = at.parse().unwrap();
    at.to_zoned(TimeZone::get(BERLIN).unwrap()).unwrap().timestamp().as_millisecond()
}

fn shown(at: i64) -> String {
    Timestamp::from_millisecond(at).unwrap().to_zoned(TimeZone::get(BERLIN).unwrap()).datetime().to_string()
}

struct Fixture {
    ws: Workspace,
    now: Arc<AtomicI64>,
    /// Where its file is, for what cannot be done in memory. It goes when the test ends.
    _dir: Option<TempDir>,
}

/// It is Friday, 15 January 2027, nine o'clock.
fn fixture() -> Fixture {
    with(Workspace::in_memory().unwrap(), None)
}

fn on_disk() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    with(Workspace::open(dir.path()).unwrap(), Some(dir))
}

fn with(ws: Workspace, dir: Option<TempDir>) -> Fixture {
    let now = Arc::new(AtomicI64::new(berlin("2027-01-15T09:00")));
    let clock = now.clone();
    let ws = ws.with_clock(move || clock.load(Ordering::Relaxed));
    Fixture { ws: ws.with_zone(|| TimeZone::get(BERLIN).unwrap()), now, _dir: dir }
}

impl Fixture {
    fn set(&self, at: &str) {
        self.now.store(berlin(at), Ordering::Relaxed);
    }

    /// One change as a step of its own; its id and what came out.
    fn step<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> (String, Result<T>) {
        let step = self.ws.begin_step(Origin::Agent, None, "").unwrap();
        let out = self.ws.try_edit(&step, f);
        self.ws.end_step(&step).unwrap();
        (step, out)
    }

    fn change<T>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> T {
        self.step(f).1.unwrap()
    }

    fn refused<T: std::fmt::Debug>(&self, f: impl FnOnce(&mut Edit) -> Result<T>) -> Refusal {
        let before = self.all();
        let refusal = match self.step(f).1 {
            Err(Error::Refused(refusal)) => refusal,
            other => panic!("not refused: {other:?}"),
        };
        assert_eq!(self.all(), before);
        refusal
    }

    fn look<T>(&self, f: impl FnOnce(&Reader) -> Result<T>) -> T {
        self.ws.try_read(f).unwrap()
    }

    fn all(&self) -> Vec<Reminder> {
        self.look(all)
    }

    fn create(&self, content: Content) -> String {
        self.change(|e| create(e, &content))
    }

    /// A reminder about nothing, for Berlin.
    fn at(&self, at: &str, repeat: &str) -> String {
        self.create(Content { repeat: repeat.into(), ..at_time("Müll", at) })
    }

    /// An item of a new list, due at a time in Berlin.
    fn item(&self, title: &str, due: &str) -> String {
        self.change(|e| {
            let list = match lists::list::find(e, "Haus")? {
                Some(list) => list.id,
                None => lists::list::create(e, "Haus", "", Default::default())?,
            };
            item::create(e, Target::List(&list), &lists::Content { due: due_at(due), ..lists::Content::titled(title) })
        })
    }

    fn set_due(&self, item: &str, due: Option<Due>) -> String {
        let (step, out) = self.step(|e| item::update(e, item, |content| content.due = due));
        out.unwrap();
        step
    }

    fn get(&self, id: &str) -> Reminder {
        self.look(|r| get(r, id))
    }

    /// The state, and when it rings next in Berlin.
    fn next(&self, id: &str) -> (State, Option<String>) {
        let reminder = self.get(id);
        (reminder.state, reminder.next.map(shown))
    }

    /// Tells that the reminder rings now, as the host does; when it rings next.
    fn rings(&self, id: &str) -> Option<String> {
        let at = self.get(id).next.expect("nothing is planned");
        self.now.store(at, Ordering::Relaxed);
        let rang = self.ws.rang(id, at).unwrap();
        assert!(rang.counts);
        assert_eq!(rang.next, self.get(id).next);
        rang.next.map(shown)
    }
}

fn at_time(title: &str, at: &str) -> Content {
    let (date, time) = at.split_once('T').unwrap();
    Content::at(title, date, time, BERLIN)
}

fn due_at(at: &str) -> Option<Due> {
    let (date, time) = at.split_once('T').unwrap();
    Some(Due { date: date.into(), time: Some(DueTime { time: time.into(), zone: BERLIN.into() }) })
}

fn before(item: &str, minutes: i64) -> Content {
    Content { title: None, about: Some(About::Item(item.into())), when: When::BeforeDue { minutes }, repeat: String::new() }
}

fn open(at: &str) -> (State, Option<String>) {
    (State::Open, Some(format!("{at}:00")))
}

const HELD: (State, Option<String>) = (State::Held, None);
const OVER: (State, Option<String>) = (State::Over, None);
