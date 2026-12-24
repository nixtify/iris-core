//! A time of day as one token.

/// The hour and minute of "7:30" or "7.30".
pub(super) fn split_clock(token: &str, sep: char) -> Option<(i64, i64)> {
    let (h, m) = token.split_once(sep)?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 || !h.chars().chain(m.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((h.parse().ok()?, m.parse().ok()?))
}
