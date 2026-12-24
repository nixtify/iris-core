//! Several times of day in one sentence: "um 7, 12 und 19 Uhr", "morgens und abends".

use super::rhythm::scanner;
use super::{Clock, Period, Scanner, TimeExpr};
use crate::lang::LangPack;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeOfDay {
    pub clock: Option<Clock>,
    pub period: Option<Period>,
}

impl TimeOfDay {
    /// `expr` with this time of day.
    pub fn on(&self, expr: &TimeExpr) -> TimeExpr {
        TimeExpr { clock: self.clock, period: self.period, ..expr.clone() }
    }
}

/// A time of day in the sentence.
struct Found {
    time: TimeOfDay,
    /// The token behind it.
    end: usize,
    /// It cannot be anything else; a number alone can.
    sure: bool,
    /// It says which half of the day: "pm", "abends".
    half_said: bool,
}

impl Scanner<'_> {
    /// Tries at `i` the times that follow the one already found; returns the tokens consumed, 0 for none.
    pub(super) fn more_times(&mut self, i: usize) -> usize {
        let first = TimeOfDay { clock: self.expr.clock, period: self.expr.period };
        let and = LangPack::phrase_at(self.t, i, &self.lang.time.and_words);
        let next = i > 0 && self.used[i - 1];
        if let (true, Some(n)) = (next, and) {
            self.heard.unclear |= self.another_day(i + n);
        }
        if (first.clock.is_none() && first.period.is_none()) || !(next || and.is_some()) {
            return 0;
        }
        // "7 Uhr morgens", "morgens um 7": one time, said in two parts
        if and.is_none() && (first.clock.is_none() || (first.period.is_none() && self.period_at(i).is_some())) {
            return 0;
        }
        let Some(more) = self.times_from(i) else { return 0 };
        let end = more.last().map_or(i, |last| last.end);
        // "… an die Tabletten und um 19 Uhr": away from the first time only a clock time at the end of the sentence
        if !next && (end != self.t.len() || more.iter().any(|m| m.time.clock.is_none())) {
            return 0;
        }
        // "um 7 und 9 pm" leaves the first half of the day open, "7 Uhr 12 und 19 Uhr" whether 12 is an hour
        let half_open = first.clock.is_some_and(|c| !c.exact) && first.period.is_none() && more.iter().any(|m| m.half_said);
        self.heard.unclear |= half_open || (next && self.minute_or_hour(i));
        let mut times: Vec<TimeOfDay> = std::iter::once(first).chain(more.iter().map(|m| m.time)).collect();
        // "morgens und abends um 7"
        if let Some(clock) = times.last().and_then(|last| last.clock).filter(|c| !c.exact) {
            times.iter_mut().filter(|t| t.clock.is_none()).for_each(|t| t.clock = Some(clock));
        }
        // "um 7 und um 19 Uhr" is on a 24-hour clock, so 7 is in the morning
        if times.iter().any(|t| t.clock.is_some_and(|c| c.exact)) {
            times.iter_mut().filter_map(|t| t.clock.as_mut()).for_each(|c| c.exact = true);
        }
        self.expr.clock = times[0].clock;
        self.heard.times = times;
        self.mark(i, end - i)
    }

    /// The times from `i` on, the last one behind "und": "12 und 19 Uhr", "und abends".
    fn times_from(&self, i: usize) -> Option<Vec<Found>> {
        let mut found: Vec<Found> = Vec::new();
        let mut at = i;
        loop {
            let and = LangPack::phrase_at(self.t, at, &self.lang.time.and_words);
            let next = self.time_of_day(at + and.unwrap_or(0))?;
            at = next.end;
            let last = and.is_some() && next.sure;
            found.push(next);
            if last {
                return Some(found);
            }
        }
    }

    /// The time of day at `i`: "um 19 Uhr", "abends", "7 abends", "abends um 7" or a number that may be an hour.
    fn time_of_day(&self, i: usize) -> Option<Found> {
        let w = &self.lang.time;
        let (before, n) = self.period_at(i).unzip();
        let at = i + n.unwrap_or(0);
        let mut alone = scanner(self.t, self.lang);
        let taken = alone.clock(at);
        let (clock, mut end) = match self.num(at) {
            _ if taken > 0 => (alone.expr.clock, at + taken),
            Some((hour @ 0..=24, n)) if self.t.get(at + n).is_none_or(|t| w.units.seconds(t).is_none()) => {
                alone.set_clock(hour, 0, false);
                (alone.expr.clock, at + n)
            }
            _ => (None, at),
        };
        let behind = if before.is_none() && clock.is_some() { self.period_at(end) } else { None };
        end += behind.map_or(0, |(_, n)| n);
        let period = before.or(behind.map(|(period, _)| period));
        if clock.is_none() && period.is_none() {
            return None;
        }
        let half = |t: &&str| [&w.am, &w.pm].into_iter().flatten().any(|m| *t == m || t.strip_suffix(m.as_str()).is_some_and(|h| h.ends_with(|c: char| c.is_ascii_digit())));
        Some(Found { time: TimeOfDay { clock, period }, end, sure: taken > 0 || period.is_some(), half_said: period.is_some() || self.t[i..end].iter().any(half) })
    }

    fn period_at(&self, i: usize) -> Option<(Period, usize)> {
        let p = &self.lang.time.periods;
        [(&p.morning, Period::Morning), (&p.afternoon, Period::Afternoon), (&p.evening, Period::Evening), (&p.night, Period::Night)]
            .into_iter()
            .find_map(|(list, period)| Some((period, LangPack::phrase_at(self.t, i, list)?)))
    }

    /// Whether another single day stands at `i`: "heute und morgen", "morgen und am Freitag".
    fn another_day(&self, i: usize) -> bool {
        let w = &self.lang.time;
        let at = i + usize::from(self.word(i, &w.date_fillers));
        LangPack::lookup_at(self.t, at, &w.day_offsets).is_some() || self.t.get(at).is_some_and(|t| w.weekdays.contains_key(*t))
    }

    /// Whether the minutes in front of `i` could be an hour of their own: "7 Uhr, 12 und 19 Uhr" without its comma.
    fn minute_or_hour(&self, i: usize) -> bool {
        let minutes = self.expr.clock.is_some_and(|c| (1..=24).contains(&c.minute));
        minutes && i > 1 && self.num(i - 1).is_some() && self.word(i - 2, &self.lang.time.oclock)
    }
}
