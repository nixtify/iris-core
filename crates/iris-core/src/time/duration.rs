//! Lengths of time: "eine halbe Stunde", "1 Stunde 30", "two and a half minutes".

use crate::lang::LangPack;

/// A length of time ("5 minutes", "eine halbe Stunde", "1 hour 30 minutes") and the tokens it used.
pub fn scan_duration(tokens: &[&str], lang: &LangPack) -> Option<(i64, Vec<bool>)> {
    let mut used = vec![false; tokens.len()];
    let mut total = 0i64;
    let mut i = 0;
    while i < tokens.len() {
        if let Some((secs, n)) = duration_at(tokens, i, lang) {
            total += secs;
            used[i..i + n].iter_mut().for_each(|u| *u = true);
            i += n;
            if let Some(k) = LangPack::phrase_at(tokens, i, &lang.time.and_words) {
                if duration_at(tokens, i + k, lang).is_some() {
                    used[i..i + k].iter_mut().for_each(|u| *u = true);
                    i += k;
                }
            }
        } else {
            i += 1;
        }
    }
    (total > 0).then_some((total, used))
}

/// One "number unit" or fraction phrase at `i`: seconds and tokens covered.
pub(crate) fn duration_at(t: &[&str], i: usize, lang: &LangPack) -> Option<(i64, usize)> {
    if let Some((secs, n)) = LangPack::lookup_at(t, i, &lang.time.fractions) {
        return Some((*secs, n));
    }
    let and_half = |at: usize| LangPack::phrase_at(t, at, &lang.time.and_half);
    let unit_at = |at: usize| t.get(at).and_then(|word| lang.time.units.seconds(word));
    let (value, mut half, mut n) = match lang.number_at(t, i) {
        Some((value, n)) => (value, false, n),
        // "zweieinhalb"
        None => {
            let word = t.get(i)?;
            let whole = lang.time.half_suffix.iter().find_map(|suffix| word.strip_suffix(suffix.as_str()))?;
            (lang.number_at(&[whole], 0)?.0, true, 1)
        }
    };
    if value == 1 && !half {
        if let Some((secs, k)) = LangPack::lookup_at(t, i + n, &lang.time.fractions) {
            return Some((*secs, n + k));
        }
    }
    // "2 1/2 Minuten", "two and a half minutes"
    if let Some(k) = and_half(i + n).filter(|_| !half) {
        half = true;
        n += k;
    }
    let unit = unit_at(i + n)?;
    n += 1;
    let mut secs = value * unit + if half { unit / 2 } else { 0 };
    // "two hours and a half", but "and a half hour" is a length of its own
    if let Some(k) = and_half(i + n).filter(|k| !half && unit_at(i + n + k).is_none()) {
        secs += unit / 2;
        n += k;
    }
    if let Some((more, k)) = left_out(t, i + n, unit, lang) {
        secs += more;
        n += k;
    }
    Some((secs, n))
}

/// "1 Stunde 30", "5 Minuten 30": the smaller unit left out, when nothing follows that the number could count.
/// Not a "one": "für zehn Minuten ein" ends on the verb.
fn left_out(t: &[&str], at: usize, unit: i64, lang: &LangPack) -> Option<(i64, usize)> {
    let smaller = match unit {
        3600 => 60,
        60 => 1,
        _ => return None,
    };
    let (value, n) = lang.number_at(t, at).filter(|(value, _)| (2..60).contains(value))?;
    t.get(at + n).is_none_or(|next| lang.time.after_minutes.iter().any(|w| w == next)).then_some((value * smaller, n))
}
