//! A day that was named but is not understood: "an Heiligabend", "Mittwoch nächster Woche", "am 24.". Read past, the reminder
//! or alarm would come on another day, so it is noticed and asked about.

use super::{DayRef, Scanner, TimeExpr, Unclear};
use crate::lang::LangPack;
use std::ops::Range;

pub(super) const DAY: i64 = 86_400;

impl Scanner<'_> {
    /// The words of a day that is not understood, empty when there are none.
    pub(super) fn unknown_day(&self, out: &[bool]) -> Range<usize> {
        let rest = self.rest(out);
        let named = self.named_days(&rest).into_iter().find(|day| !self.day_is_said(day) && (self.heard.whole || !self.about_it(day)));
        if let Some(day) = named {
            return day;
        }
        if self.heard.whole { self.strange_word(&rest) } else { 0..0 }
    }

    /// Where the language's words for days that are not understood stand among the words that are left.
    fn named_days(&self, rest: &[&str]) -> Vec<Range<usize>> {
        let Some(re) = &self.lang.time.unknown.day_rx else { return Vec::new() };
        // what is understood stands between them, so that no words are joined across it; "a week from tomorrow" keeps its "from"
        let lead = &self.lang.time.unknown.lead;
        let shown = |i: usize| if rest[i].is_empty() && !self.word(i, lead) { "·" } else { self.t[i] };
        let text = (0..rest.len()).map(shown).collect::<Vec<_>>().join(" ");
        let at = |byte: usize| text[..byte].matches(' ').count();
        re.captures_iter(&text).filter_map(|c| c.name("day")).map(|m| at(m.start())..at(m.end()) + 1).collect()
    }

    /// Whether the time before these words is complete, so that they say something else: "morgen um 8, vor dem Urlaub die Pflanzen
    /// zu gießen", "in zwei Stunden". "Heute in einem Monat" goes on counting from the day.
    fn day_is_said(&self, day: &Range<usize>) -> bool {
        if self.expr.relative_secs.is_some_and(|secs| secs % DAY != 0) {
            return true;
        }
        let w = &self.lang.time;
        let before = |n: usize| day.start.checked_sub(n);
        let complete = match self.expr.day {
            Some(DayRef::Offset(_)) => before(1).is_some_and(|at| !w.day_offsets.contains_key(self.t[at])),
            // "am 23.12. um 7 an Silvester denken", but a year belongs to the date: "am 24.12. um 7 nächstes Jahr"
            Some(DayRef::Date { .. }) if !self.word(day.start, &w.repeat.about) => false,
            Some(DayRef::Date { .. }) => before(1).is_some_and(|at| self.word(at, &w.oclock)) || before(2).is_some_and(|at| self.word(at, &w.clock_markers)),
            _ => false,
        };
        complete && self.expr.clock.is_some() && !self.used[day.start..].contains(&true)
    }

    /// Whether these words are what a reminder is about: "morgen um 7 an die Reise nächste Woche", "an Weihnachten um 7". Next to
    /// the time they belong to it.
    fn about_it(&self, day: &Range<usize>) -> bool {
        let w = &self.lang.time.repeat;
        let opens = |at: usize| !self.used[at] && (self.word(at, &w.about) || self.word(at, &w.clause));
        // "an Weihnachten" is the day only when what it is about is said as well: "an Silvester um 7, den Müll rauszubringen"
        if self.word(day.start, &w.about) && !(0..self.t.len()).any(|at| !day.contains(&at) && !self.used[at] && !self.word(at, &self.lang.time.unknown.request)) {
            return true;
        }
        // "um 18 Uhr Geschenke für Weihnachten kaufen"
        if self.word(day.start, &self.lang.time.unknown.purpose) && self.used[..day.start].contains(&true) {
            return true;
        }
        let beside_time = self.used[day.start.saturating_sub(1)] || self.used.get(day.end) == Some(&true);
        !beside_time && (0..day.start).any(|at| opens(at) && self.used[..at].contains(&true))
    }

    /// A word that has no place in a request for an alarm, unless it says what the alarm is for: "Weck mich an Mariä Himmelfahrt um
    /// 7". Behind the time often follows why ("…, der Zug fährt um 8"), so there only a word as in "um 7 an Fronleichnam" counts.
    fn strange_word(&self, rest: &[&str]) -> Range<usize> {
        let w = &self.lang.time;
        // with "morgen" or "in zwei Stunden" the day is known, whatever else is said
        if matches!(self.expr.day, Some(DayRef::Offset(_))) || self.expr.relative_secs.is_some() {
            return 0..0;
        }
        let Some(plain) = &w.unknown.plain_rx else { return 0..0 };
        let (mut purpose, mut timed) = (false, false);
        for (i, word) in rest.iter().enumerate() {
            if word.is_empty() {
                purpose = false;
                timed = self.expr.clock.is_some();
                continue;
            }
            purpose |= self.word(i, &w.unknown.purpose);
            let day = w.weekdays.contains_key(*word) || w.day_offsets.contains_key(*word);
            let led = i > 0 && self.word(i - 1, &w.unknown.lead);
            // "auf 8 Stunden": the time is what is missing
            let number = self.expr.clock.is_none() && self.expr.day.is_none() && self.num(i).is_some();
            if !purpose && !day && !number && !plain.is_match(word) && (led || !timed) {
                return i..i + 1;
            }
        }
        0..0
    }
}

impl Scanner<'_> {
    /// What only the talk so far or a second look could tell: "zur gleichen Zeit", and a time that belongs to another day
    /// than the sentence began with ("tonight about the meeting tomorrow at 9").
    pub(super) fn said_elsewhere(&self) -> Option<Unclear> {
        let w = &self.lang.time;
        let found = |list: &[String]| (0..self.t.len()).find_map(|at| LangPack::phrase_at(self.t, at, list).map(|n| at..at + n));
        // a time beside it counts: "um 7, gleiche Zeit wie gestern"
        // "daran, die Pillen zur gleichen Zeit zu nehmen" is what it is about
        let asked = |at: &Range<usize>| !(0..at.start).any(|i| self.word(i, &w.repeat.clause));
        if self.expr.clock.is_none() && self.expr.relative_secs.is_none() && found(&w.same_time).filter(asked).is_some() {
            return Some(Unclear::SameTime);
        }
        let today = found(&w.today_words)?;
        let clock_at = |at: usize| self.word(at, &w.clock_markers) && self.num(at + 1).is_some();
        // "heute um 20 Uhr an den Test morgen": the clock stands with today
        if clock_at(today.end) {
            return None;
        }
        let about = (today.end..self.t.len()).find(|at| self.word(*at, &w.repeat.about) || self.word(*at, &w.repeat.clause))?;
        let other = |at: usize| w.weekdays.contains_key(self.t[at]) || w.day_offsets.get(self.t[at]).is_some_and(|days| *days > 0);
        (about + 1..self.t.len()).any(|at| other(at) && clock_at(at + 1)).then_some(Unclear::Day)
    }
}

impl TimeExpr {
    /// "in drei Tagen um 7", "morgen in einer Woche": whole days to go are the day, once something else says when on it. Returns
    /// whether the day is not clear, because the days would be counted from one that has no date yet ("Montag in einer Woche").
    pub(super) fn count_days(&mut self) -> bool {
        let Some(secs) = self.relative_secs.filter(|secs| secs % DAY == 0) else { return false };
        let from = match self.day {
            None if self.clock.is_none() && self.period.is_none() => return false,
            None => 0,
            Some(DayRef::Offset(days)) => days,
            Some(_) => return true,
        };
        self.day = Some(DayRef::Offset(from.saturating_add((secs / DAY) as i32)));
        self.relative_secs = None;
        false
    }

    /// The same without its day.
    pub fn without_day(self) -> TimeExpr {
        TimeExpr { day: None, relative_secs: None, ..self }
    }

    /// Whether it says on which day.
    pub fn has_day(&self) -> bool {
        self.day.is_some() || self.relative_secs.is_some()
    }
}
