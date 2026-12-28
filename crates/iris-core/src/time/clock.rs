//! Parts of a time of day.

use super::Scanner;

/// The hour and minute of "7:30" or "7.30".
pub(super) fn split_clock(token: &str, sep: char) -> Option<(i64, i64)> {
    let (h, m) = token.split_once(sep)?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 || !h.chars().chain(m.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((h.parse().ok()?, m.parse().ok()?))
}

impl Scanner<'_> {
    /// "um 7 30", "seven thirty": the minutes behind the hour that ends at `at`, without "Uhr". Sets the clock and returns
    /// the token behind them, unless what follows could be what the number counts ("um 9 50 Euro").
    pub(super) fn spoken_minutes(&mut self, at: usize, hour: i64) -> Option<usize> {
        let lang = self.lang;
        let w = &lang.time;
        // "7 05" and "sieben null fünf" have their nought said
        let nought = |i: usize| self.t.get(i).is_some_and(|x| x.len() == 2 && x.starts_with('0'));
        let (minute, n) = match self.num(at)? {
            (0, 1) => self.num(at + 1).filter(|(minute, _)| (1..10).contains(minute)).map(|(minute, n)| (minute, n + 1))?,
            (minute, n) if (10..60).contains(&minute) || (nought(at) && (1..10).contains(&minute)) => (minute, n),
            _ => return None,
        };
        let mut end = at + n;
        let closes = self.t.get(end).is_none_or(|next| [&w.after_minutes, &w.oclock, &w.am, &w.pm].iter().any(|list| list.iter().any(|x| x == next)));
        // "um 7, 12 und 19 Uhr" are three times
        let another = self.word(end, &w.and_words) && self.num(end + 1).is_some();
        if !closes || another || !(0..24).contains(&hour) || !self.set_clock(hour, minute, false) {
            return None;
        }
        end += usize::from(self.word(end, &w.oclock));
        Some(end + self.meridiem(end))
    }

    /// am/pm after a time at `i`: converts the clock and returns the tokens it took.
    pub(super) fn meridiem(&mut self, i: usize) -> usize {
        let lang = self.lang;
        let w = &lang.time;
        let (am, pm) = (self.word(i, &w.am), self.word(i, &w.pm));
        if let (true, Some(c)) = (am || pm, self.expr.clock.as_mut()) {
            if pm && c.hour < 12 {
                c.hour += 12;
            }
            if am && c.hour == 12 {
                c.hour = 0;
            }
            c.exact = true;
            return 1;
        }
        0
    }
}
