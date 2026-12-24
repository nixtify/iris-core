//! An alarm that goes from one time to another: "von 7 auf 8 Uhr", "from 7 to 8". The time it had is not the one to set.

use super::rhythm::scanner;
use super::{Clock, Scanner};

impl Scanner<'_> {
    /// Reads both times at `i`, keeps the new one and returns the tokens consumed.
    pub(super) fn moved_clock(&mut self, i: usize) -> Option<usize> {
        let w = &self.lang.time;
        if !self.heard.whole {
            return None;
        }
        // "my 7 o'clock alarm to 8", "move it to 8"
        if self.word(i, &w.moved_to) && !(i > 0 && self.num(i - 1).is_some()) {
            // "auf 7, nicht auf 8", "auf 7 statt auf 8": the time to set was said before
            let said = (0..i).any(|at| self.used[at] && self.word(at, &w.moved_to));
            if said || (i > 0 && self.word(i - 1, &w.repeat.not)) {
                return None;
            }
            let (clock, end) = self.hour_at(i + 1)?;
            self.expr.clock = Some(clock);
            return Some(end - i);
        }
        let from = self.word(i, &w.repeat.from);
        if !(from || self.word(i, &w.clock_markers)) {
            return None;
        }
        let onto = self.hour_at(i + 1)?.1;
        // "at 7 to 8" is seven minutes to eight
        if !self.word(onto, &w.moved_to) || !(from || !self.word(onto, &w.to)) {
            return None;
        }
        let (clock, end) = self.hour_at(onto + 1)?;
        self.expr.clock = Some(clock);
        Some(end - i)
    }

    /// The time of day at `i`, an hour alone as well, and the token behind it.
    fn hour_at(&self, i: usize) -> Option<(Clock, usize)> {
        let mut alone = scanner(self.t, self.lang);
        // "7 to 8" would be read as one time
        let (hour, n) = self.num(i).filter(|(hour, _)| (0..=24).contains(hour)).unzip();
        let bare = n.map(|n| i + n).filter(|at| self.word(*at, &self.lang.time.moved_to) || self.t.get(*at).is_none());
        if let (Some(hour), Some(end)) = (hour, bare) {
            alone.set_clock(hour, 0, false);
            return Some((alone.expr.clock?, end));
        }
        let taken = alone.clock(i);
        if taken > 0 {
            return Some((alone.expr.clock?, i + taken));
        }
        let end = i + n?;
        // "auf 8 Stunden" is no hour
        if self.t.get(end).is_some_and(|t| self.lang.time.units.seconds(t).is_some()) {
            return None;
        }
        alone.set_clock(hour?, 0, false);
        Some((alone.expr.clock?, end))
    }
}
