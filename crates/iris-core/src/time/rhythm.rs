//! Reading in a sentence how something repeats: "montags", "Montag bis Freitag", "jeden Tag außer Sonntag". A rhythm that
//! is not by weekdays ("jeden zweiten Montag") is noticed and not guessed.

use super::{period_of, Clock, DayRef, Repeat, Scan, Scanner, TimeExpr, TimeOfDay};
use crate::lang::LangPack;
use std::ops::Range;

/// Why it is not clear when something repeats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unclear {
    /// It leaves something out that is no weekday: "jeden Tag außer in den Ferien".
    Exception,
    /// It leaves days out, and nothing repeats they could be left out of: "um 7, Sonntag ausgenommen".
    NothingRepeats,
    /// Another rhythm than by weekdays, several days without one, or several times: "jeden zweiten Montag".
    Rhythm,
    /// A day that is not known: "an Heiligabend", "Mittwoch nächster Woche".
    Day,
    /// A time that was said before: "zur gleichen Zeit".
    SameTime,
    /// Nothing is open but which of its [`Scan::times`] is meant: all of them.
    Times,
}

/// What a [`Scanner`] noticed beside the time itself.
#[derive(Default)]
pub(super) struct Heard {
    /// The sentence is about nothing but a time.
    pub(super) whole: bool,
    /// The time an alarm goes away from.
    pub(super) moved_from: Option<Clock>,
    /// An alarm should move by some time.
    pub(super) moved_by: bool,
    /// … by whole days.
    pub(super) moved_days: bool,
    /// Where a single day was named.
    day_at: Option<usize>,
    /// Several weekdays without "jeden": every week or once each, which only the rest of the sentence tells.
    listed: Vec<u8>,
    /// "immer".
    always: bool,
    /// Days that repeat without "jeden": "montags", "Montag bis Freitag".
    series: bool,
    /// Something about the repetition stands behind the clock time, where another time may belong to it.
    behind_clock: bool,
    /// All times of day when there are several.
    pub(super) times: Vec<TimeOfDay>,
    pub(super) unclear: bool,
}

/// Everything about time in `tokens`. `whole` says that the sentence is about nothing else.
pub(super) fn read(tokens: &[&str], lang: &LangPack, whole: bool) -> Scan {
    let nothing = vec![false; tokens.len()];
    let Some((range, days, clear)) = exception(tokens, lang) else { return plain(tokens, lang, whole, &nothing) };
    let mut out = nothing.clone();
    out[range].fill(true);
    let mut scan = plain(tokens, lang, whole, &out);
    if let Some(kept) = scan.expr.repeat.as_ref().filter(|_| clear).and_then(|r| r.without(&days)) {
        scan.expr.repeat = Some(kept);
        scan.used.iter_mut().zip(out).for_each(|(used, out)| *used |= out);
        return scan;
    }
    let repeats = scan.expr.repeat.is_some();
    let left_out = |i: usize| out[i] && day_word(tokens[i], lang).is_some();
    let scan = plain(tokens, lang, whole, &nothing);
    // the day that is left out must not be the one that is taken
    let taken = scan.expr.repeat.is_some() || (0..tokens.len()).any(|i| left_out(i) && scan.used[i]);
    let why = if clear && !repeats { Unclear::NothingRepeats } else { Unclear::Exception };
    Scan { unclear: if taken { Some(why) } else { scan.unclear }, ..scan }
}

/// The scan without the tokens that are `out`.
fn plain(tokens: &[&str], lang: &LangPack, whole: bool, out: &[bool]) -> Scan {
    let mut s = scanner(tokens, lang);
    s.heard.whole = whole;
    s.heard.behind_clock = out.contains(&true);
    s.run(out);
    let day_open = s.expr.count_days() || s.heard.moved_days;
    s.settle();
    let rhythm = s.heard.unclear || s.other_rhythm() || s.second_time(out) || (whole && s.left_over(out));
    let unknown = s.unknown_day(out);
    let unclear = match (rhythm, day_open || !unknown.is_empty()) {
        (true, _) => Some(Unclear::Rhythm),
        // from which day on something repeats is a matter of its rhythm
        (_, true) => Some(if s.expr.repeat.is_some() { Unclear::Rhythm } else { Unclear::Day }),
        _ => (!s.heard.times.is_empty()).then_some(Unclear::Times),
    };
    let unclear = unclear.or(s.said_elsewhere());
    Scan { expr: s.expr, used: s.used, times: s.heard.times, unclear, unknown, moved_from: s.heard.moved_from, moved_by: s.heard.moved_by }
}

pub(super) fn scanner<'a>(t: &'a [&'a str], lang: &'a LangPack) -> Scanner<'a> {
    Scanner { t, lang, expr: TimeExpr::default(), used: vec![false; t.len()], heard: Heard::default() }
}

impl Scanner<'_> {
    fn run(&mut self, out: &[bool]) {
        let mut i = 0;
        while i < self.t.len() {
            i += if out[i] { 1 } else { self.step(i).max(1) };
        }
    }

    fn before(&self, i: usize, list: &[String]) -> bool {
        i > 0 && self.word(i - 1, list)
    }

    pub(super) fn just_used(&self, i: usize) -> bool {
        i > 0 && self.used[i - 1]
    }

    /// Whether a weekday was named right in front of `i`.
    pub(super) fn behind_day(&self, i: usize) -> bool {
        self.expr.day.is_some() || (self.just_used(i) && day_word(self.t[i - 1], self.lang).is_some())
    }

    /// Whether a weekday at `i` only belongs to what a repeated reminder is about ("jeden Montag … den Bericht für Freitag").
    /// "ab Freitag" says when it starts.
    pub(super) fn beside_repeat(&self, i: usize) -> bool {
        let w = &self.lang.time;
        let of_days = !matches!(self.expr.repeat, None | Some(Repeat::Weekly));
        of_days && !self.before(i, &w.repeat.starting) && !days_at(self.t, i, self.lang).0.is_empty()
    }

    /// Whether what stands at `i` is what a reminder is about, and not when it comes: behind "dass" once a time was named,
    /// behind "an" once a single day was.
    fn in_title(&self, i: usize) -> bool {
        let w = &self.lang.time.repeat;
        let once = self.heard.day_at.filter(|at| !self.before(*at, &w.starting));
        !self.heard.whole && (0..i).any(|at| (self.word(at, &w.clause) && self.used[..at].contains(&true)) || (self.word(at, &w.about) && once.is_some_and(|day| day < at)))
    }

    /// Takes the repetition in the `n` tokens from `i` on.
    fn repeats(&mut self, i: usize, n: usize, repeat: Repeat) -> usize {
        let lang = self.lang;
        self.heard.behind_clock |= self.expr.repeat.is_some() && self.expr.clock.is_some();
        self.expr.repeat = Some(match self.expr.repeat.take() {
            Some(before) => before.and(&repeat),
            None => repeat,
        });
        if self.before(i, &lang.time.repeat.always) {
            self.mark(i - 1, 1);
        }
        if let Some(part) = self.t[i..i + n].iter().find_map(|t| compound(t, lang)).map(|(_, part, _)| part) {
            self.part_of_day(part);
        }
        self.mark(i, n)
    }

    fn part_of_day(&mut self, name: &str) {
        match period_of(name) {
            Some(period) => self.expr.period = self.expr.period.or(Some(period)),
            None => self.heard.unclear = true,
        }
    }

    /// Tries a repetition at `i`; returns the tokens consumed, 0 for none.
    pub(super) fn repetition(&mut self, i: usize) -> usize {
        let lang = self.lang;
        let w = &lang.time.repeat;
        for (list, repeat) in [(&w.daily, Repeat::Daily), (&w.weekdays, Repeat::Weekdays), (&w.weekly, Repeat::Weekly)] {
            if let Some(n) = LangPack::phrase_at(self.t, i, list) {
                return self.repeats(i, n, repeat);
            }
        }
        if self.word(i, &lang.time.every_words) {
            // "jeden Morgen"
            if let Some(part) = self.t.get(i + 1).and_then(|t| w.parts.get(*t)) {
                self.part_of_day(part);
                return self.repeats(i, 2, Repeat::Daily);
            }
            let (named, end, _) = days_at(self.t, i + 1, lang);
            if !named.is_empty() {
                return self.repeats(i, end - i, Repeat::Days(named));
            }
        }
        if self.limited(i) {
            self.heard.unclear = true;
        }
        // "immer um 7"
        if self.word(i, &w.always) && self.word(i + 1, &lang.time.clock_markers) {
            self.heard.always = true;
            return self.mark(i, 1);
        }
        self.days_without_every(i)
    }

    /// "montags", "von Montag bis Freitag", "immer am Montag", "am Montag und Dienstag".
    fn days_without_every(&mut self, i: usize) -> usize {
        let lang = self.lang;
        let w = &lang.time.repeat;
        let first = i + usize::from(self.word(i, &w.from));
        let (days, end, _) = days_at(self.t, first, lang);
        if days.is_empty() || self.in_title(i) {
            return 0;
        }
        let named = &self.t[first..end];
        let range = named.iter().any(|t| w.through.iter().any(|x| x == t));
        // "my weekends" is no time, "on weekends" is
        let placed = first > i || self.just_used(i) || named.len() > 1 || self.before(i, &w.always);
        let all = named.iter().any(|t| all_of(t, lang)) || (placed && named.iter().any(|t| w.weekends.iter().any(|x| x == t)));
        if range || all {
            // behind another repetition only when it goes on with it: "werktags und samstags"
            if self.expr.repeat.is_some() && !self.just_used(i) && !self.before(i, &lang.time.and_words) {
                return 0;
            }
            self.heard.series = true;
            return self.repeats(i, end - i, Repeat::Days(days));
        }
        if first > i || self.expr.day.is_some() || !matches!(self.expr.repeat, None | Some(Repeat::Weekly)) {
            return 0;
        }
        let behind = self.word(end, &w.always);
        if behind || self.before(i, &w.always) {
            self.heard.always = true;
            self.heard.listed = days;
            let start = i - usize::from(self.before(i, &w.always));
            self.used[start..end + usize::from(behind)].fill(true);
            return end + usize::from(behind) - i;
        }
        if named.iter().any(|t| w.weekend.iter().chain(&w.weekends).any(|x| x == t)) {
            return 0;
        }
        if let (Some((dow, part, _)), [_]) = (compound(self.t[end - 1], lang), days.as_slice()) {
            self.part_of_day(part);
            self.once_on(dow, i);
            return self.mark(i, end - i);
        }
        if days.len() > 1 {
            self.once_on(days[0], i);
            self.heard.listed = days;
            return self.mark(i, end - i);
        }
        0
    }

    fn once_on(&mut self, dow: u8, i: usize) {
        self.expr.day = Some(DayRef::Weekday { dow, next: false });
        self.day_named(i);
    }

    /// Notes that a single day stands at `i`; "ab" in front of it belongs to it.
    pub(super) fn day_named(&mut self, i: usize) {
        self.heard.day_at = Some(i);
        if self.before(i, &self.lang.time.repeat.starting) {
            self.mark(i - 1, 1);
        }
    }

    /// Whether a repetition is limited at `i`: "jeden Tag bis Freitag", "jeden Montag im Dezember".
    fn limited(&self, i: usize) -> bool {
        let w = &self.lang.time;
        let until = self.word(i, &w.repeat.until);
        if self.expr.repeat.is_none() || !(until || self.word(i, &w.repeat.within)) || !(self.heard.whole || self.just_used(i)) {
            return false;
        }
        let filled = i + 1 + usize::from(self.word(i + 1, &w.repeat.day_fillers));
        let Some(word) = self.t.get(filled) else { return false };
        let dated = || w.weekdays.contains_key(*word) || w.day_offsets.contains_key(*word) || ((filled > i + 1 || word.contains('.')) && word.starts_with(|c: char| c.is_ascii_digit()));
        w.months.contains_key(*word) || (until && dated())
    }

    /// Puts together what the sentence said in several places: "am Montag und Mittwoch … jede Woche".
    fn settle(&mut self) {
        let heard = &mut self.heard;
        let expr = &mut self.expr;
        let weekly = expr.repeat == Some(Repeat::Weekly);
        if heard.listed.len() > usize::from(!heard.always) {
            if heard.always || weekly {
                expr.repeat = Some(Repeat::Days(std::mem::take(&mut heard.listed)));
                expr.day = None;
            } else {
                heard.unclear |= expr.repeat.is_none();
            }
        } else if heard.always && expr.repeat.is_none() {
            expr.repeat = match expr.day {
                None => Some(Repeat::Daily),
                Some(DayRef::Weekday { dow, .. }) => Some(Repeat::Days(vec![dow])),
                _ => None,
            };
        }
        if let Some(Repeat::Days(days)) = &expr.repeat {
            expr.repeat = Repeat::on(days);
        }
        // "morgen und sonntags"
        let once = heard.day_at.is_some_and(|at| at == 0 || !self.lang.time.repeat.starting.iter().any(|x| x == self.t[at - 1]));
        heard.unclear |= once && expr.day.is_some() && (heard.series || (heard.whole && !matches!(expr.repeat, None | Some(Repeat::Weekly))));
    }

    /// Whether it says another rhythm than one by weekdays: "jeden zweiten Montag", "alle zwei Wochen".
    fn other_rhythm(&self) -> bool {
        let Some(re) = &self.lang.time.repeat.other_rx else { return false };
        let text = self.t.join(" ");
        let found = re.find_iter(&text).any(|m| !self.in_title(text[..m.start()].matches(' ').count()));
        found
    }

    /// Whether another time belongs to a part of the repetition: "jeden Tag um 7 und sonntags um 9".
    fn second_time(&self, out: &[bool]) -> bool {
        (self.heard.behind_clock || self.heard.whole) && self.expr.repeat.is_some() && {
            let rest = self.rest(out);
            let mut again = scanner(&rest, self.lang);
            again.run(&vec![false; rest.len()]);
            again.expr.clock.is_some()
        }
    }

    /// The tokens that are not understood, the others empty.
    pub(super) fn rest(&self, out: &[bool]) -> Vec<&str> {
        self.t.iter().enumerate().map(|(i, t)| if self.used[i] || out[i] { "" } else { t }).collect()
    }

    /// Whether days are left over in a sentence that is about nothing but a time.
    fn left_over(&self, out: &[bool]) -> bool {
        let w = &self.lang.time;
        // "morgen, Mittwoch": the same day once more
        let dated = matches!(self.expr.day, Some(DayRef::Offset(_) | DayRef::Date { .. }));
        self.rest(out).iter().enumerate().any(|(i, t)| {
            let limit = self.expr.repeat.is_some() && (self.word(i, &w.repeat.until) || w.months.contains_key(*t));
            let day = day_word(t, self.lang).is_some() && !(dated && w.weekdays.contains_key(*t));
            !t.is_empty() && (limit || day || self.word(i, &w.every_words))
        })
    }
}

/// The weekdays named from `tokens[i]` on ("am Samstag und Sonntag", "Montag bis Freitag") and the token behind them. Whether
/// that was all of it: not when "und" is followed by something that is no day ("Sonntag und Feiertage").
fn days_at(tokens: &[&str], i: usize, lang: &LangPack) -> (Vec<u8>, usize, bool) {
    let w = &lang.time;
    let filler = |at: usize| tokens.get(at).is_some_and(|t| w.repeat.day_fillers.iter().any(|f| f == t));
    let (mut days, mut end, mut at) = (Vec::new(), i, i);
    loop {
        // "am" belongs to a day at the start or behind "und", not in "jeden Freitag an den Samstag denken"
        let joined = at > end;
        while (joined || days.is_empty()) && filler(at) {
            at += 1;
        }
        let Some(found) = tokens.get(at).and_then(|t| day_word(t, lang)) else { return (days, end, !joined) };
        days.extend(&found);
        at += 1;
        if let ([from], Some(n)) = (found.as_slice(), LangPack::phrase_at(tokens, at, &w.repeat.through)) {
            let last = (at + n..tokens.len()).find(|at| !filler(*at)).unwrap_or(tokens.len());
            if let Some([to]) = tokens.get(last).and_then(|t| day_word(t, lang)).as_deref() {
                days.extend((1..=(to + 7 - from) % 7).map(|n| (from + n - 1) % 7 + 1));
                at = last + 1;
            }
        }
        end = at;
        at += LangPack::phrase_at(tokens, at, &w.and_words).unwrap_or(0);
    }
}

/// "sonntag", "sonntags", "sonntagabend" or "wochenende" as weekdays.
fn day_word(token: &str, lang: &LangPack) -> Option<Vec<u8>> {
    let w = &lang.time;
    if w.repeat.weekend.iter().chain(&w.repeat.weekends).any(|x| x == token) {
        return Some(vec![6, 7]);
    }
    let day = |t: &str| w.weekdays.get(t).map(|d| vec![*d]);
    let ending = || w.repeat.day_endings.iter().find_map(|e| day(token.strip_suffix(e.as_str())?));
    day(token).or_else(ending).or_else(|| compound(token, lang).map(|(d, _, _)| vec![d]))
}

/// Whether a word means every one of a weekday: "montags", "montagabends".
fn all_of(token: &str, lang: &LangPack) -> bool {
    let w = &lang.time;
    let ending = w.repeat.all_endings.iter().any(|e| token.strip_suffix(e.as_str()).is_some_and(|t| w.weekdays.contains_key(t)));
    ending || compound(token, lang).is_some_and(|(_, _, all)| all)
}

/// "montagabend" as the weekday and the part of the day, and whether every one is meant ("montagabends").
fn compound<'a>(token: &str, lang: &'a LangPack) -> Option<(u8, &'a str, bool)> {
    let w = &lang.time;
    w.weekdays.iter().find_map(|(day, dow)| {
        let part = token.strip_prefix(day.as_str()).filter(|part| !part.is_empty())?;
        let all = || w.repeat.all_endings.iter().find_map(|e| w.repeat.parts.get(part.strip_suffix(e.as_str())?));
        w.repeat.parts.get(part).map(|p| (*dow, p.as_str(), false)).or_else(|| all().map(|p| (*dow, p.as_str(), true)))
    })
}

/// Where the sentence leaves days out, which ones, and whether that is clear.
fn exception(tokens: &[&str], lang: &LangPack) -> Option<(Range<usize>, Vec<u8>, bool)> {
    let w = &lang.time.repeat;
    let is = |i: usize, list: &[String]| tokens.get(i).is_some_and(|t| list.iter().any(|x| x == t));
    // "nicht" can belong to what a reminder is about ("daran, nicht am Sonntag zu arbeiten"): only at the end of the sentence
    let at_end = || {
        (0..tokens.len()).find_map(|i| {
            let not = LangPack::phrase_at(tokens, i, &w.not);
            let (days, end, clear) = days_at(tokens, i + not.unwrap_or(0), lang);
            // "sonntags nicht mehr", or "not on Sundays anymore"
            let behind = LangPack::phrase_at(tokens, end, if not.is_some() { &w.not_end } else { &w.except_behind });
            let whole = !days.is_empty() && (not.is_some() || behind.is_some()) && end + behind.unwrap_or(0) == tokens.len();
            let start = i - usize::from(i > 0 && is(i - 1, &w.except_lead));
            whole.then_some((start..tokens.len(), days, clear || behind.is_some()))
        })
    };
    // "außer Sonntag" stands anywhere, "every day but Sunday" too, but "but" alone is no exception
    for i in 0..tokens.len() {
        let strong = LangPack::phrase_at(tokens, i, &w.except);
        let Some(n) = strong.or_else(|| LangPack::phrase_at(tokens, i, &w.but)) else { continue };
        let (days, end, clear) = days_at(tokens, i + n, lang);
        if !days.is_empty() {
            return Some((i..end, days, clear));
        }
        if strong.is_some() {
            return at_end().or(Some((i..end, days, false)));
        }
    }
    at_end()
}
