//! How something repeats, and on which days: "jeden Montag und Mittwoch", "jeden Tag außer Sonntag".

use super::Scan;
use crate::lang::LangPack;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Daily,
    Weekdays,
    Weekly,
    /// ISO weekdays.
    Days(Vec<u8>),
}

impl Repeat {
    /// The stored form, shared with the Android app's database.
    pub fn code(&self) -> String {
        match self {
            Repeat::Daily => "daily".into(),
            Repeat::Weekdays => "weekdays".into(),
            Repeat::Weekly => "weekly".into(),
            Repeat::Days(d) => format!("days:{}", d.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")),
        }
    }

    /// On `days`, whatever their order: all seven are "daily". `None` without any.
    pub fn on(days: &[u8]) -> Option<Repeat> {
        let days: Vec<u8> = (1..=7).filter(|d| days.contains(d)).collect();
        match days.as_slice() {
            [] => None,
            [1, 2, 3, 4, 5, 6, 7] => Some(Repeat::Daily),
            [1, 2, 3, 4, 5] => Some(Repeat::Weekdays),
            _ => Some(Repeat::Days(days)),
        }
    }

    /// Its ISO weekdays; none for "weekly", which means the day of the date beside it.
    pub fn days(&self) -> Vec<u8> {
        match self {
            Repeat::Daily => (1..=7).collect(),
            Repeat::Weekdays => (1..=5).collect(),
            Repeat::Weekly => Vec::new(),
            Repeat::Days(days) => days.clone(),
        }
    }

    /// The same without `left_out`, `None` when that leaves no day or it says no days ("weekly").
    fn without(&self, left_out: &[u8]) -> Option<Repeat> {
        Repeat::on(&self.days().into_iter().filter(|d| !left_out.contains(d)).collect::<Vec<_>>())
    }

    /// As it is said to the user: "täglich", "täglich außer Sonntag", "jeden Montag und Mittwoch".
    pub fn spoken(&self, lang: &LangPack) -> String {
        let named = |days: &[u8]| {
            let names: Vec<&str> = days.iter().filter_map(|d| lang.format.weekday_names.get((*d as usize).checked_sub(1)?).map(String::as_str)).collect();
            match names.as_slice() {
                [head @ .., last] if !head.is_empty() => format!("{} {} {last}", head.join(", "), lang.format.list_and),
                _ => names.concat(),
            }
        };
        match self {
            Repeat::Days(days) if days.len() > 4 => {
                let missing: Vec<u8> = (1..=7).filter(|d| !days.contains(d)).collect();
                lang.messages.get("repeat.daily_except", &[("days", &named(&missing))])
            }
            Repeat::Days(days) => lang.messages.get("repeat.days", &[("days", &named(days))]),
            other => lang.messages.get(&format!("repeat.{}", other.code()), &[]),
        }
    }
}

/// The weekdays named from `tokens[i]` on ("am Samstag und Sonntag", "on weekends") and the token behind them. Whether that
/// was all of it: not when "und" is followed by something that is no day ("Sonntag und Feiertage").
pub(super) fn days_at(tokens: &[&str], i: usize, lang: &LangPack) -> (Vec<u8>, usize, bool) {
    let w = &lang.time;
    let (mut days, mut end, mut at) = (Vec::new(), i, i);
    loop {
        // "am" belongs to a day at the start or behind "und", not in "jeden Freitag an den Samstag denken"
        let joined = at > end;
        while (joined || days.is_empty()) && tokens.get(at).is_some_and(|t| w.repeat.day_fillers.iter().any(|f| f == t)) {
            at += 1;
        }
        let Some(found) = tokens.get(at).and_then(|t| day_word(t, lang)) else { return (days, end, !joined) };
        days.extend(found);
        at += 1;
        end = at;
        at += LangPack::phrase_at(tokens, at, &w.and_words).unwrap_or(0);
    }
}

/// "sonntag", "sonntags" or "wochenende" as weekdays.
fn day_word(token: &str, lang: &LangPack) -> Option<Vec<u8>> {
    let w = &lang.time;
    if w.repeat.weekend.iter().any(|x| x == token) {
        return Some(vec![6, 7]);
    }
    let day = |t: &str| w.weekdays.get(t).map(|d| vec![*d]);
    day(token).or_else(|| w.repeat.day_endings.iter().find_map(|e| day(token.strip_suffix(e.as_str())?)))
}

/// Scans with the days a repetition leaves out taken out of it. `plain` scans the tokens that are not `true` in its argument.
/// When an exception stands beside a repetition and is not understood, [`Scan::unclear`] says so.
pub(super) fn leave_out(tokens: &[&str], lang: &LangPack, plain: impl Fn(&[bool]) -> Scan) -> Scan {
    let nothing = vec![false; tokens.len()];
    let Some((range, days, clear)) = exception(tokens, lang) else { return plain(&nothing) };
    let mut out = nothing.clone();
    out[range].fill(true);
    let mut scan = plain(&out);
    if let Some(kept) = scan.expr.repeat.as_ref().filter(|_| clear).and_then(|r| r.without(&days)) {
        scan.expr.repeat = Some(kept);
        scan.used.iter_mut().zip(out).for_each(|(used, out)| *used |= out);
        return scan;
    }
    let scan = plain(&nothing);
    Scan { unclear: scan.expr.repeat.is_some(), ..scan }
}

/// Where the sentence leaves days out, which ones, and whether that is clear.
fn exception(tokens: &[&str], lang: &LangPack) -> Option<(std::ops::Range<usize>, Vec<u8>, bool)> {
    let w = &lang.time.repeat;
    // "außer Sonntag" stands anywhere, "every day but Sunday" too, but "but" alone is no exception
    for i in 0..tokens.len() {
        let strong = LangPack::phrase_at(tokens, i, &w.except);
        let Some(n) = strong.or_else(|| LangPack::phrase_at(tokens, i, &w.but)) else { continue };
        let (days, end, clear) = days_at(tokens, i + n, lang);
        if strong.is_some() || !days.is_empty() {
            let clear = clear && !days.is_empty();
            return Some((i..end, days, clear));
        }
    }
    // "nicht" can belong to what a reminder is about ("daran, nicht am Sonntag zu arbeiten"): only at the end of the sentence
    let not = |i: usize| tokens.get(i).is_some_and(|t| w.not.iter().any(|n| n == t));
    (0..tokens.len()).find_map(|i| {
        let from = i + usize::from(not(i));
        let (days, end, clear) = days_at(tokens, from, lang);
        let behind = from == i && not(end);
        let whole = !days.is_empty() && (from > i || behind) && end + usize::from(behind) == tokens.len();
        whole.then_some((i..tokens.len(), days, clear || behind))
    })
}
