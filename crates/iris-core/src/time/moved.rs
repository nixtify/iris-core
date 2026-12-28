//! An alarm that goes from one time to another: "von 7 auf 8 Uhr", "from 7 to 8". The time it had is not the one to set.

use super::rhythm::scanner;
use super::unknown::DAY;
use super::{duration_at, Clock, Scanner};

impl Scanner<'_> {
    /// Reads both times at `i`, keeps the new one and returns the tokens consumed.
    pub(super) fn moved_clock(&mut self, i: usize) -> Option<usize> {
        let w = &self.lang.time;
        if !self.heard.whole {
            return None;
        }
        // "my 7 o'clock alarm to 8", "move it to 8"
        if self.word(i, &w.moved_to) && !(i > 0 && (self.num(i - 1).is_some() || w.units.seconds(self.t[i - 1]).is_some())) {
            // "auf 7, nicht auf 8", "auf 7 statt auf 8": the time to set was said before
            let said = (0..i).any(|at| self.used[at] && self.word(at, &w.moved_to));
            // "to 6 and to 7": two alarms, and only one can be meant
            self.heard.unclear |= said && i > 0 && self.word(i - 1, &w.and_words) && self.hour_at(i + 1).is_some();
            if said || (i > 0 && self.word(i - 1, &w.repeat.not)) {
                return None;
            }
            let (clock, end) = self.hour_at(i + 1)?;
            self.heard.moved_from = self.expr.clock.replace(clock);
            return Some(end - i);
        }
        let from = self.word(i, &w.repeat.from);
        if !(from || self.word(i, &w.clock_markers)) {
            return None;
        }
        let (old, onto) = self.old_hour_at(i + 1)?;
        // "at 7 to 8" is seven minutes to eight
        if !self.word(onto, &w.moved_to) || !(from || !self.word(onto, &w.to)) {
            return None;
        }
        let (clock, end) = self.hour_at(onto + 1)?;
        self.expr.clock = Some(clock);
        self.heard.moved_from = Some(old);
        Some(end - i)
    }

    /// "um 7 um eine Stunde": by how much, which does not say at what time. Returns the tokens consumed.
    pub(super) fn moved_by(&mut self, i: usize) -> Option<usize> {
        let w = &self.lang.time;
        if !self.heard.whole || !self.word(i, &w.moved_by) {
            return None;
        }
        let (secs, n) = duration_at(self.t, i + 1, self.lang)?;
        // "um 7 um einen Tag" leaves the day open and not the time
        if secs % DAY == 0 {
            self.heard.moved_days = true;
            return None;
        }
        let end = i + 1 + n;
        // "um 5 Minuten nach 7"
        if self.word(end, &w.past) || self.word(end, &w.to) {
            return None;
        }
        self.heard.moved_by = true;
        Some(end - i)
    }

    /// The time at `i` that an alarm goes away from. "7 to 8" is no time here, but "ten to seven to eight" begins with one.
    fn old_hour_at(&self, i: usize) -> Option<(Clock, usize)> {
        let w = &self.lang.time;
        let minutes = |n: i64| n % 5 == 0;
        if let Some((hour, n)) = self.num(i).filter(|(_, n)| self.word(i + n, &w.moved_to)) {
            let two = self.num(i + n + 1).is_some_and(|(next, k)| !minutes(next) && self.word(i + n + 1 + k, &w.moved_to));
            if !(minutes(hour) && two) {
                return self.bare_hour(hour, i + n);
            }
        }
        self.hour_at(i)
    }

    /// The time of day at `i`, an hour alone as well, and the token behind it.
    fn hour_at(&self, i: usize) -> Option<(Clock, usize)> {
        let mut alone = scanner(self.t, self.lang);
        let taken = alone.clock(i);
        if taken > 0 {
            return Some((alone.expr.clock?, i + taken));
        }
        let (hour, n) = self.num(i)?;
        // "auf 8 Stunden" is no hour
        if self.t.get(i + n).is_some_and(|t| self.lang.time.units.seconds(t).is_some()) {
            return None;
        }
        let mut minutes = scanner(self.t, self.lang);
        if let Some(end) = minutes.spoken_minutes(i + n, hour) {
            return Some((minutes.expr.clock?, end));
        }
        self.bare_hour(hour, i + n)
    }

    fn bare_hour(&self, hour: i64, end: usize) -> Option<(Clock, usize)> {
        let mut alone = scanner(self.t, self.lang);
        alone.set_clock(hour, 0, false);
        Some((alone.expr.clock?, end))
    }
}
