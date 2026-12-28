//! Several times of day in one sentence: "um 7, 12 und 19 Uhr", "morgens und abends".
//!
//! Each of them becomes a reminder, so only a list that cannot mean anything else is taken. What looks like a list and is
//! not clear is [`Heard::unclear`](super::rhythm::Heard), and nothing is set. A number that may as well count something
//! ("und 10 Eier") or a time that belongs to the title ("den Film um 18 und um 20 Uhr") stays where it was.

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

/// How surely the words of a time are one.
#[derive(Clone, Copy, PartialEq)]
enum Said {
    /// "19 Uhr", "7 pm", "halb acht", "abends".
    Fully,
    /// "um 8": a time, unless what follows is what it counts.
    Marked,
    /// "12": only between others.
    Number,
}

/// A time of day in the sentence.
struct Found {
    time: TimeOfDay,
    /// Its first token and the one behind it.
    start: usize,
    end: usize,
    said: Said,
}

/// The times that follow one, and how they hang together.
#[derive(Default)]
struct Chain {
    items: Vec<Found>,
    /// Whether "und" stands in front of each.
    joined: Vec<bool>,
    /// "und um 25 Uhr": meant as a time and none.
    broken: bool,
}

impl Scanner<'_> {
    /// Tries at `i` the times that follow the one already found; returns the tokens consumed, 0 for none.
    pub(super) fn more_times(&mut self, i: usize) -> usize {
        let and = LangPack::phrase_at(self.t, i, &self.lang.time.and_words);
        let next = i > 0 && self.used[i - 1];
        if let (true, Some(n)) = (next, and) {
            self.heard.unclear |= self.another_day(i + n);
        }
        let mut first = TimeOfDay { clock: self.expr.clock, period: self.expr.period };
        let mut from = i;
        if first.clock.is_none() && first.period.is_none() {
            // "7 und 19 Uhr" as an answer: a number alone in front of a list
            let Some(lead) = (i == 0).then(|| self.time_of_day(0)).flatten().filter(|f| f.said == Said::Number) else { return 0 };
            (first, from) = (lead.time, lead.end);
        } else if !(and.is_some() || (next && self.list_goes_on(first, i))) {
            return 0;
        }
        let mut chain = self.times_from(from);
        let joined = |chain: &Chain| (0..chain.items.len()).rev().find(|&at| chain.joined[at] && (chain.items[at].said != Said::Number || self.ends_here(chain.items[at].end)));
        let beside = next || from != i;
        let Some(last) = joined(&chain) else {
            // "um 8 Uhr 14 Uhr 20 Uhr": times side by side, without the "und" that would make them a list
            // ("von 18 Uhr auf 19 Uhr" has a word between them and is none)
            let side_by_side = and.is_none() && beside && chain.items.iter().any(|f| f.said == Said::Fully && self.num(f.start).is_some() && self.has_clock_word(f));
            self.heard.unclear |= beside && (chain.broken || side_by_side);
            return 0;
        };
        chain.items.truncate(last + 1);
        let end = chain.items[last].end;
        // "… an die Tabletten und um 19 Uhr": away from the first time only a full time that closes the sentence
        if !beside {
            let marked = |f: &Found| self.word(f.start, &self.lang.time.clock_markers) && f.said == Said::Fully && f.time.clock.is_some();
            if end != self.t.len() || !chain.items.iter().all(marked) || self.title_has_time(i) {
                return 0;
            }
        }
        // "um 7 und um 10 Eier kaufen": a time, or what it counts
        self.heard.unclear |= chain.broken || (chain.items[last].said == Said::Marked && !self.ends_here(end));
        let mut times: Vec<TimeOfDay> = std::iter::once(first).chain(chain.items.iter().map(|f| f.time)).collect();
        let spans: Vec<(usize, usize)> = std::iter::once((0, from)).chain(chain.items.iter().map(|f| (f.start, f.end))).collect();
        self.heard.unclear |= spans.iter().any(|&(start, end)| self.loose_minute(start, end)) || (next && self.minute_or_hour(i));
        // "um 7 pm und um 9", "7 und 9 pm": which half of the day the other one is meant for is open
        let halves: Vec<bool> = spans.iter().map(|&(start, end)| self.t[start..end].iter().any(|t| self.says_half(t))).collect();
        let open = |t: &TimeOfDay| t.period.is_none() && t.clock.is_none_or(|c| !c.exact);
        self.heard.unclear |= halves.contains(&true) && times.iter().zip(&halves).any(|(t, half)| !half && open(t));
        // "jeden Abend um 7 und um 9": the evening may be meant for both
        self.heard.unclear |= times.iter().any(|t| t.period.is_some()) && times.iter().any(open);
        // "morgens und abends um 7"
        if let Some(clock) = times.last().and_then(|last| last.clock).filter(|c| !c.exact) {
            times.iter_mut().filter(|t| t.clock.is_none()).for_each(|t| t.clock = Some(clock));
        }
        // "mittags und um 6", "um 18:30 und halb acht": behind a later time the earlier hour may be the afternoon one
        let behind_later = |at: usize| times[..at].iter().filter_map(|t| t.clock).any(|before| before.exact && times[at].clock.is_some_and(|c| before.hour > c.hour));
        self.heard.unclear |= (1..times.len()).any(|at| open(&times[at]) && behind_later(at));
        // "um 7 und um 19 Uhr" is on a 24-hour clock, so 7 is in the morning; midnight says nothing about that
        if times.iter().any(|t| t.clock.is_some_and(|c| c.exact && c.hour != 0)) {
            times.iter_mut().filter_map(|t| t.clock.as_mut()).for_each(|c| c.exact = true);
        }
        (self.expr.clock, self.expr.period) = (times[0].clock, times[0].period);
        self.heard.times = times;
        self.mark(i, end - i)
    }

    /// Whether the list goes on at `i` without "und": "um 7, 12 und …", "morgens mittags und …". "7 Uhr morgens" and
    /// "morgens um 7" are one time said in two parts.
    fn list_goes_on(&self, first: TimeOfDay, i: usize) -> bool {
        let part_of_first = first.period.is_none() && self.period_at(i).is_some();
        let named = || self.period_at(i).is_some() || LangPack::lookup_at(self.t, i, &self.lang.time.named).is_some();
        !part_of_first && (first.clock.is_some() || named())
    }

    /// The times from `at` on.
    fn times_from(&self, mut at: usize) -> Chain {
        let mut chain = Chain::default();
        loop {
            let and = LangPack::phrase_at(self.t, at, &self.lang.time.and_words);
            let mut start = at + and.unwrap_or(0);
            // "jeden Morgen und jeden Abend"
            if and.is_some() && self.word(start, &self.lang.time.every_words) && self.period_at(start + 1).is_some() {
                start += 1;
            }
            let Some(found) = self.time_of_day(start) else {
                chain.broken = and.is_some() && self.meant_as_time(start);
                return chain;
            };
            at = found.end;
            chain.joined.push(and.is_some());
            chain.items.push(found);
        }
    }

    /// The time of day at `i`: "um 19 Uhr", "abends", "7 abends", "abends um 7" or a number that may be an hour.
    fn time_of_day(&self, i: usize) -> Option<Found> {
        let w = &self.lang.time;
        let (before, n) = self.period_at(i).unzip();
        let at = i + n.unwrap_or(0);
        let mut alone = scanner(self.t, self.lang);
        let taken = alone.clock(at);
        let (clock, mut end, mut said) = match self.num(at) {
            _ if taken > 0 => {
                let marked = self.word(at, &w.clock_markers) && self.num(at + 1).is_some_and(|(_, n)| n + 1 == taken);
                (alone.expr.clock, at + taken, if marked { Said::Marked } else { Said::Fully })
            }
            // "abends 5 Tropfen": behind a part of the day a number alone is a time only when nothing is left to count
            Some((hour @ 0..=24, n)) if self.t.get(at + n).is_none_or(|t| w.units.seconds(t).is_none()) && (before.is_none() || self.ends_here(at + n) || LangPack::phrase_at(self.t, at + n, &w.and_words).is_some()) => {
                alone.set_clock(hour, 0, false);
                (alone.expr.clock, at + n, Said::Number)
            }
            _ => (None, at, Said::Number),
        };
        // "mittags um 12": the same time once more
        if LangPack::lookup_at(self.t, at, &w.named).is_some() && self.word(end, &w.clock_markers) {
            end += self.num(end + 1).filter(|&(hour, _)| clock.is_some_and(|c| hour == i64::from(c.hour))).map_or(0, |(_, n)| n + 1);
        }
        let behind = if before.is_none() && clock.is_some() { self.period_at(end) } else { None };
        end += behind.map_or(0, |(_, n)| n);
        let period = before.or(behind.map(|(period, _)| period));
        if clock.is_none() && period.is_none() {
            return None;
        }
        if period.is_some() {
            said = Said::Fully;
        }
        Some(Found { time: TimeOfDay { clock, period }, start: i, end, said })
    }

    fn period_at(&self, i: usize) -> Option<(Period, usize)> {
        let p = &self.lang.time.periods;
        [(&p.morning, Period::Morning), (&p.afternoon, Period::Afternoon), (&p.evening, Period::Evening), (&p.night, Period::Night)]
            .into_iter()
            .find_map(|(list, period)| Some((period, LangPack::phrase_at(self.t, i, list)?)))
    }

    /// Whether nothing at `i` could be what a number in front of it counts: the sentence ends, or goes on with "an …",
    /// with days or with a repetition.
    fn ends_here(&self, i: usize) -> bool {
        let w = &self.lang.time;
        let lists = [&w.repeat.about, &w.repeat.clause, &w.every_words, &w.and_words, &w.date_fillers];
        let phrases = [&w.repeat.daily, &w.repeat.weekdays, &w.repeat.weekly, &w.repeat.except];
        i >= self.t.len() || lists.iter().any(|l| self.word(i, l)) || phrases.iter().any(|l| LangPack::phrase_at(self.t, i, l).is_some()) || w.day_offsets.contains_key(self.t[i])
    }

    /// Whether the words at `i` are meant as a time: "um 25", "25 Uhr".
    fn meant_as_time(&self, i: usize) -> bool {
        let w = &self.lang.time;
        let marked = usize::from(self.word(i, &w.clock_markers));
        self.num(i + marked).is_some_and(|(_, n)| {
            let behind = i + marked + n;
            let full = self.word(behind, &w.oclock) || self.word(behind, &w.am) || self.word(behind, &w.pm);
            full || (marked == 1 && self.t.get(behind).is_none_or(|t| w.units.seconds(t).is_none()))
        })
    }

    /// Whether what stands between the first time and `i` names a time of its own, so that the list belongs to the title.
    fn title_has_time(&self, i: usize) -> bool {
        let w = &self.lang.time;
        let after = self.used[..i].iter().rposition(|used| *used).map_or(0, |at| at + 1);
        (after..i).any(|at| {
            let marked = self.word(at, &w.clock_markers) && self.num(at + 1).is_some();
            let full = self.num(at).is_some_and(|(_, n)| [&w.oclock, &w.am, &w.pm].into_iter().any(|l| self.word(at + n, l)));
            marked || full
        })
    }

    fn has_clock_word(&self, found: &Found) -> bool {
        self.t[found.start..found.end].iter().any(|t| self.lang.time.oclock.iter().any(|o| o == t) || self.says_half(t))
    }

    /// Whether a word says which half of the day: "pm", "7pm".
    fn says_half(&self, token: &str) -> bool {
        let w = &self.lang.time;
        [&w.am, &w.pm].into_iter().flatten().any(|m| token == m || token.strip_suffix(m.as_str()).is_some_and(|h| h.ends_with(|c: char| c.is_ascii_digit())))
    }

    /// Whether the number behind "Uhr" may be something else than minutes: "19 Uhr zwei Tabletten", "19 Uhr 20 Tropfen".
    fn loose_minute(&self, start: usize, end: usize) -> bool {
        (start..end).any(|at| {
            self.word(at, &self.lang.time.oclock) && at + 1 < end && self.num(at + 1).is_some_and(|(minute, n)| minute < 10 || !self.ends_here(at + 1 + n))
        })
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
