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
