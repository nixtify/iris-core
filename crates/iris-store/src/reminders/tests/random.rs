//! Many random changes to items and their reminders, with a clock that moves, a host that rings, and steps taken back and
//! brought back in any order. What must hold does so after each of them.

use super::*;
use crate::workspace::State as StepState;
use std::collections::BTreeSet;

/// A small generator with a fixed seed, so that a failure can be repeated.
pub(super) struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }

    pub(super) fn pick<T: Clone>(&mut self, from: &[T]) -> Option<T> {
        (!from.is_empty()).then(|| from[self.roll(from.len())].clone())
    }

    /// A time in the hours before or the days after now, to the minute.
    fn moment(&mut self, now: i64) -> (String, String) {
        let at = Timestamp::from_millisecond(now + (self.roll(4 * 24 * 60) as i64 - 8 * 60) * 60_000).unwrap();
        let at = at.to_zoned(TimeZone::get(BERLIN).unwrap()).datetime();
        (at.date().to_string(), format!("{:02}:{:02}", at.hour(), at.minute()))
    }
}

/// One random change. Many are refused.
pub(super) fn change(e: &mut Edit, dice: &mut Dice) -> Result<()> {
    let ids = |table: &str| e.rows(&format!("SELECT id FROM {table} ORDER BY created_at, id"), [], |r| r.get::<_, String>(0));
    let (lists, items, reminders) = (ids("list")?, ids("task")?, ids("reminder")?);
    let (Some(item), Some(list)) = (dice.pick(&items), dice.pick(&lists)) else { return Ok(()) };
    let (date, time) = dice.moment(e.now());
    let due = match dice.roll(6) {
        0 => None,
        1 => Some(Due { date: date.clone(), time: None }),
        _ => Some(Due { date: date.clone(), time: Some(DueTime { time: time.clone(), zone: BERLIN.into() }) }),
    };
    let content = match dice.roll(3) {
        0 => before(&item, dice.roll(300) as i64),
        n => Content {
            about: [Some(About::Item(item.clone())), None][n - 1].clone(),
            repeat: ["", "daily", "days:2,5"][dice.roll(3)].into(),
            ..Content::at("x", &date, &time, BERLIN)
        },
    };
    let reminder = dice.pick(&reminders);
    match (dice.roll(14), reminder) {
        (0, _) => item::create(e, Target::List(&list), &lists::Content { due, ..lists::Content::titled("neu") }).map(drop),
        (1, _) if items.len() > 3 => item::delete(e, &[&item], true).map(drop),
        (2, _) => item::complete(e, &item).map(drop),
        (3, _) => item::reopen(e, &item).map(drop),
        (4 | 5, _) => item::update(e, &item, |c| c.due = due),
        (6, Some(id)) => update(e, &id, |c| *c = content),
        (7, Some(id)) => update(e, &id, |c| c.title = Some("y".into())),
        (8, Some(id)) => delete(e, &id),
        (9, Some(id)) => snooze(e, &id, e.now() + (dice.roll(3 * 24 * 60) as i64 - 60) * 60_000),
        (10, Some(id)) => done(e, &id),
        _ => create(e, &content).map(drop),
    }
}

/// Everything that a step can change.
pub(super) fn rows(r: &Reader) -> Result<Vec<crate::workspace::Row>> {
    let mut rows = Vec::new();
    for table in [Table::Task, Table::Reminder] {
        for id in r.rows(&format!("SELECT id FROM {} ORDER BY id", table.name()), [], |r| r.get::<_, String>(0))? {
            let mut row = r.need(table, &id)?;
            row.remove("position");
            rows.push(row);
        }
    }
    Ok(rows)
}

pub(super) fn everything(ws: &Workspace) -> Vec<crate::workspace::Row> {
    ws.try_read(rows).unwrap()
}

/// Compares row by row, so that a failure shows the one that differs.
pub(super) fn same(a: &[crate::workspace::Row], b: &[crate::workspace::Row], at: &str) {
    a.iter().zip(b).for_each(|(a, b)| assert_eq!(a, b, "{at}"));
    assert_eq!(a.len(), b.len(), "{at}");
}

pub(super) fn check(ws: &Workspace, at: &str) {
    ws.try_read(|r| {
        for reminder in all(r)? {
            let row = r.need(Table::Reminder, &reminder.id)?;
            assert_eq!(reminder.next.is_some(), row["state"] == "open" || row["state"] == "over" && !row["snoozed_until"].is_null(), "{at}");
            let Some(About::Item(item)) = &reminder.content.about else {
                assert_ne!(reminder.state, State::Held, "{at}");
                continue;
            };
            let item = item::get(r, item)?;
            assert!(reminder.state != State::Held || item.completed_at.is_some(), "{at}: waits for an item that is open: {row:?}");
            if let When::BeforeDue { minutes } = reminder.content.when {
                let due = item.content.due.clone().and_then(|due| Some(format!("{}T{}", due.date, due.time?.time)));
                let due = due.unwrap_or_else(|| panic!("{at}: no due time: {row:?}"));
                // the clocks skip nothing in January
                assert_eq!(row["next_at"], berlin(&due) - minutes * 60_000, "{at}: {row:?}");
            }
        }
        Ok(())
    })
    .unwrap();
}

/// What the host does: tells of everything that is over, sometimes late, and then nothing is left that is.
pub(super) fn ring(f: &Fixture) -> usize {
    let now = f.now.load(Ordering::Relaxed);
    let over = f.look(|r| due(r, None, Some(now + 1)));
    for reminder in &over {
        let rang = f.ws.rang(&reminder.id, reminder.next.unwrap()).unwrap();
        assert!(rang.counts && rang.next.is_none_or(|next| next > now), "{reminder:?}: {rang:?}");
    }
    assert_eq!(f.look(|r| due(r, None, Some(now + 1))), []);
    over.len()
}

#[test]
fn whatever_happens_the_rules_hold() {
    let (mut rang, mut undone, mut later, mut refused) = (0, 0, 0, 0);
    for seed in 1..=25 {
        let f = fixture();
        let mut dice = Dice(seed);
        for title in ["a", "b", "c", "d"] {
            f.item(title, "2027-01-16T18:00");
        }
        let mut steps: Vec<String> = Vec::new();
        for turn in 0..60 {
            let at = format!("seed {seed}, turn {turn}");
            if dice.roll(3) == 0 {
                f.now.fetch_add(dice.roll(16 * 60) as i64 * 60_000, Ordering::Relaxed);
            }
            if dice.roll(2) == 0 {
                rang += ring(&f);
            }
            f.now.fetch_add(1_000, Ordering::Relaxed);
            let before = everything(&f.ws);
            let origin = [Origin::Agent, Origin::User][dice.roll(2)];
            let step = f.ws.begin_step(origin, None, "").unwrap();
            for _ in 0..=dice.roll(3) {
                match f.ws.try_edit(&step, |e| change(e, &mut dice)) {
                    Ok(()) | Err(Error::Refused(_)) => {}
                    Err(error) => panic!("{at}: {error:?}"),
                }
                check(&f.ws, &at);
            }
            if !f.ws.end_step(&step).unwrap() {
                continue;
            }
            // right away it gives the state of before, and there and back again that of now
            let after = everything(&f.ws);
            let back = f.ws.undo(&step).unwrap();
            same(&everything(&f.ws), &before, &at);
            let again = f.ws.undo(&back.by).unwrap();
            same(&everything(&f.ws), &after, &at);
            steps.push(again.by);
            // and later, with ringing and other changes since, all of it or nothing
            let step = dice.pick(&steps[steps.len().saturating_sub(8)..]).unwrap();
            if dice.roll(2) == 0 && f.ws.step(&step).unwrap().state != StepState::Undone {
                let before = everything(&f.ws);
                let ids = |rows: &[crate::workspace::Row]| rows.iter().map(|row| row["id"].to_string()).collect::<BTreeSet<_>>();
                match f.ws.undo(&step) {
                    Ok(taken) => {
                        undone += 1;
                        check(&f.ws, &at);
                        let there = everything(&f.ws);
                        later += usize::from(ids(&there) != ids(&before));
                        f.ws.undo(&taken.by).unwrap();
                        check(&f.ws, &at);
                        assert_eq!(ids(&everything(&f.ws)), ids(&before), "{at}");
                    }
                    Err(crate::workspace::Error::Refused(problems)) => {
                        refused += 1;
                        assert!(!problems.is_empty());
                        assert_eq!(everything(&f.ws), before, "{at}");
                    }
                    Err(error) => panic!("{at}: {error:?}"),
                }
            }
        }
    }
    let counts = format!("{rang} rang, {undone} undone, {later} with rows, {refused} refused");
    assert!(rang > 200 && undone > 200 && later > 100 && refused > 50, "{counts}");
}
