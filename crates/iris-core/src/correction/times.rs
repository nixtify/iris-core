//! The time in a request, piece by piece, so that one piece can take the place of another.

use crate::lang::LangPack;
use crate::text::Token;
use crate::time::{duration_at, scan, scan_duration, TimeExpr};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// "5 Minuten", with the "in" in front of it.
    Length,
    Day,
    Period,
    Clock,
    Repeat,
}

struct Piece {
    kind: Kind,
    words: Range<usize>,
}

/// What a sentence says about time.
pub(super) struct Times {
    pieces: Vec<Piece>,
    means: Meaning,
}

#[derive(Clone, PartialEq)]
struct Meaning {
    length: Option<i64>,
    rest: TimeExpr,
}

impl Times {
    /// `None` when it is not clear what the times in `tokens` are.
    pub fn of(tokens: &[Token], lang: &LangPack) -> Option<Self> {
        let words: Vec<&str> = tokens.iter().map(|t| t.norm.as_str()).collect();
        let (length, counted) = scan_duration(&words, lang).map_or((None, vec![false; words.len()]), |(secs, used)| (Some(secs), used));
        let others: Vec<&str> = words.iter().zip(&counted).map(|(w, counted)| if *counted { "" } else { w }).collect();
        let found = scan(&others, lang);
        if found.unclear.is_some() {
            return None;
        }
        let mut pieces: Vec<Piece> = Vec::new();
        for run in runs(&counted) {
            let from = run.start - usize::from(run.start > 0 && has(&lang.time.in_words, words[run.start - 1]));
            pieces.push(Piece { kind: Kind::Length, words: from..run.end });
        }
        for run in runs(&found.used) {
            let mut from = run.start;
            while from < run.end {
                let (kind, to) = (from + 1..=run.end).rev().find_map(|to| only_kind(&others[from..to], lang).map(|kind| (kind, to)))?;
                // "heute morgen": the second one is a part of the day
                let of_day = kind == Kind::Day && pieces.last().is_some_and(|p| p.kind == Kind::Day && p.words.end == from) && lang.time.period_after_day.contains_key(others[from]);
                pieces.push(Piece { kind: if of_day { Kind::Period } else { kind }, words: from..to });
                from = to;
            }
        }
        pieces.sort_by_key(|p| p.words.start);
        Some(Self { pieces, means: Meaning { length, rest: found.expr } })
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Where the last of them ends.
    pub fn end(&self) -> Option<usize> {
        self.pieces.iter().map(|p| p.words.end).max()
    }

    fn has(&self, kind: Kind) -> bool {
        self.pieces.iter().any(|p| p.kind == kind)
    }

    /// The only piece of this kind.
    fn one(&self, kind: Kind) -> Option<&Piece> {
        let mut all = self.pieces.iter().filter(|p| p.kind == kind);
        all.next().filter(|_| all.next().is_none())
    }

    /// The words that say nothing about time. A word such as "um" in front of one belongs to it.
    pub fn others(&self, tokens: &[Token], lang: &LangPack) -> Vec<Token> {
        let of_time = |i: usize| self.pieces.iter().any(|p| p.words.contains(&i) || (p.words.start == i + 1 && has(&lang.time.clock_markers, &tokens[i].norm)));
        (0..tokens.len()).filter(|i| !of_time(*i)).map(|i| tokens[i].clone()).collect()
    }

    /// `tokens`, whose times these are, with the `new` ones of `said` in place of those they correct. `None` when it is not
    /// clear which these are, or when the result would say something else.
    pub fn with(&self, tokens: &[Token], new: &Times, said: &[Token], lang: &LangPack) -> Option<Vec<Token>> {
        if self.is_empty() || !self.clear(tokens, lang) || !new.clear(said, lang) {
            return None;
        }
        let gone = self.corrected_by(new)?;
        let (old_length, old_clock) = (self.one(Kind::Length), self.one(Kind::Clock));
        if let (Some(old), Some(length)) = (old_length, new.one(Kind::Length)) {
            // "1 Stunde 30 Minuten, nein, 40 Minuten": one of the two, or both?
            if lengths(tokens, &old.words, lang) > lengths(said, &length.words, lang) {
                return None;
            }
        }
        if let (Some(_), Some(clock)) = (gone.iter().find(|p| p.kind == Kind::Length), new.one(Kind::Clock)) {
            // "eine halbe Stunde, nein, auf 20": a number alone makes no time of day out of a length, but "um 8" is one
            let number = clock.words.end - 1;
            let lead = number.checked_sub(1).map(|i| &said[i].norm);
            let alone = lead.is_none_or(|lead| lang.time.clock_markers.iter().skip(1).any(|m| m == lead));
            if is_number(&said[number], lang) && alone {
                return None;
            }
        }
        let marker = |tokens: &[Token], at: usize| tokens.get(at).filter(|t| has(&lang.time.clock_markers, &t.norm)).cloned();
        let mut put: Vec<Token> = Vec::new();
        for piece in &new.pieces {
            let words = &said[piece.words.clone()];
            match (piece.kind, old_length, old_clock) {
                (Kind::Length, Some(old), _) => {
                    // "auf 5 Minuten, nein, in 10": the word in front of it stays as it was
                    put.extend(tokens[old.words.start..].first().filter(|t| has(&lang.time.in_words, &t.norm)).cloned());
                    put.extend(words.iter().skip(usize::from(has(&lang.time.in_words, &words[0].norm))).cloned());
                }
                (Kind::Length, None, Some(old)) if !has(&lang.time.in_words, &words[0].norm) => {
                    // "auf 5, nein, 10 Minuten": only a number was meant to be a length
                    if old.words.len() > 2 || !is_number(&tokens[old.words.end - 1], lang) {
                        return None;
                    }
                    put.extend(marker(tokens, old.words.start));
                    put.extend_from_slice(words);
                }
                (Kind::Clock, _, Some(old)) if marker(said, piece.words.start).is_none() => {
                    put.extend(marker(tokens, old.words.start));
                    put.extend_from_slice(words);
                }
                _ => put.extend_from_slice(words),
            }
            if let (Kind::Clock, Some(old), Some(clock)) = (piece.kind, old_clock, new.means.rest.clock) {
                // "at 5 pm, no, 6"
                let half = half_of_day(&tokens[old.words.end - 1], lang).filter(|_| !clock.exact && !new.has(Kind::Period));
                put.extend(half);
            }
        }
        let at = gone.iter().map(|p| p.words.start).min().or_else(|| self.pieces.first().map(|p| p.words.start))?;
        let mut out: Vec<Token> = Vec::new();
        for (i, token) in tokens.iter().enumerate() {
            if i == at {
                out.append(&mut put);
            }
            if !gone.iter().any(|p| p.words.contains(&i)) {
                out.push(token.clone());
            }
        }
        out.iter_mut().for_each(|t| t.sep = false);
        let result = Times::of(&out, lang)?;
        (result.means == self.meaning_with(new, &gone, &result)).then_some(out)
    }

    /// The pieces that `new` takes the place of, `None` when that is not clear.
    fn corrected_by(&self, new: &Times) -> Option<Vec<&Piece>> {
        let exact = new.means.rest.clock.is_some_and(|c| c.exact);
        let mut kinds: Vec<Kind> = new.pieces.iter().map(|p| p.kind).collect();
        if new.has(Kind::Length) {
            // "in 10 Minuten" is a time of its own
            if !self.has(Kind::Length) {
                if self.has(Kind::Repeat) {
                    return None;
                }
                kinds.extend([Kind::Clock, Kind::Day, Kind::Period]);
            }
        } else if !kinds.iter().any(|kind| self.has(*kind)) {
            kinds.push(Kind::Length);
        }
        if new.has(Kind::Repeat) {
            kinds.push(Kind::Day);
        } else if new.has(Kind::Day) && self.has(Kind::Repeat) {
            // "jeden Montag, nein, Dienstag": every one?
            return None;
        }
        if exact {
            kinds.push(Kind::Period);
        }
        Some(self.pieces.iter().filter(|p| kinds.contains(&p.kind)).collect())
    }

    /// What the corrected sentence has to say.
    fn meaning_with(&self, new: &Times, gone: &[&Piece], result: &Times) -> Meaning {
        let stays = |kind: Kind| !gone.iter().any(|p| p.kind == kind);
        let (old, rest) = (&self.means.rest, &new.means.rest);
        let half = |clock: Option<crate::time::Clock>| match (clock, result.means.rest.clock) {
            // the half of the day that came along from the first time ("at 5 pm, no, 6")
            (Some(said), Some(put)) if !said.exact && put.exact && old.clock.is_some_and(|c| c.exact && c.hour / 12 == put.hour / 12) && said.hour % 12 == put.hour % 12 && said.minute == put.minute => Some(put),
            _ => clock,
        };
        let repeat_stays = stays(Kind::Repeat);
        Meaning {
            length: new.means.length.or(self.means.length.filter(|_| stays(Kind::Length))),
            rest: TimeExpr {
                relative_secs: None,
                day: rest.day.clone().or(old.day.clone().filter(|_| stays(Kind::Day))),
                clock: half(rest.clock).or(old.clock.filter(|_| stays(Kind::Clock))),
                period: rest.period.or(old.period.filter(|_| stays(Kind::Period) && repeat_stays)),
                repeat: rest.repeat.clone().or(old.repeat.clone().filter(|_| repeat_stays)),
            },
        }
    }

    /// Whether every kind of time is said once: of two times it is not clear which one is meant.
    fn clear(&self, tokens: &[Token], lang: &LangPack) -> bool {
        let once = [Kind::Length, Kind::Day, Kind::Period, Kind::Clock, Kind::Repeat].into_iter().all(|kind| !self.has(kind) || self.one(kind).is_some());
        let left: Vec<Token> = (0..tokens.len()).map(|i| if self.pieces.iter().any(|p| p.words.contains(&i)) { Token { norm: String::new(), ..tokens[i].clone() } } else { tokens[i].clone() }).collect();
        once && Times::of(&left, lang).is_some_and(|more| more.is_empty())
    }
}

/// A `said` that is only a number, as the time it stands for in `before`: "10" as "10 Minuten" or "um 10".
pub(super) fn number_as_time(said: &[Token], before: &[Token], times: &Times, lang: &LangPack) -> Option<Vec<Token>> {
    let (lead, number) = match said {
        [number] => (None, number),
        [lead, number] => (Some(lead), number),
        _ => return None,
    };
    let is = |list: &[String]| lead.is_some_and(|t| has(list, &t.norm));
    if !is_number(number, lang) || !(lead.is_none() || is(&lang.time.in_words) || is(&lang.time.clock_markers)) {
        return None;
    }
    let (length, clock) = (times.one(Kind::Length), times.one(Kind::Clock));
    let from_now = length.is_some_and(|p| has(&lang.time.in_words, &before[p.words.start].norm));
    let as_length = is(&lang.time.in_words) || match (lead, clock) {
        (_, None) => !(from_now && is(&lang.time.clock_markers)),
        // which of the two?
        (None, Some(_)) if length.is_some() => return None,
        (Some(_), Some(_)) if length.is_some() && !from_now => return None,
        _ => false,
    };
    if as_length {
        // "5 Minuten" has a unit of its own, "eine halbe Stunde" has none for another number
        let words = &before[length?.words.clone()];
        // "5 Minuten 30, nein, 40": the number said last
        if let [count, unit, last] = words {
            if is_number(count, lang) && lang.time.units.seconds(&unit.norm).is_some() && is_number(last, lang) {
                return Some(vec![count.clone(), unit.clone(), number.clone()]);
            }
        }
        let [.., count, unit] = words else { return None };
        let one = words.len() - usize::from(from_now) == 2 && is_number(count, lang) && lang.time.units.seconds(&unit.norm).is_some();
        return one.then(|| vec![number.clone(), unit.clone()]);
    }
    let default = || lang.time.clock_markers.first().map(|m| Token { norm: m.clone(), orig: m.clone(), sep: false, stop: false });
    let own = clock.and_then(|p| before.get(p.words.start)).filter(|t| has(&lang.time.clock_markers, &t.norm)).cloned();
    Some(vec![lead.cloned().or(own).or_else(default)?, number.clone()])
}

fn has(list: &[String], word: &str) -> bool {
    list.iter().any(|w| w == word)
}

fn is_number(token: &Token, lang: &LangPack) -> bool {
    lang.number(&token.norm).is_some()
}

/// How many lengths are added up in `range` ("1 Stunde 30 Minuten" are two).
fn lengths(tokens: &[Token], range: &Range<usize>, lang: &LangPack) -> usize {
    let words: Vec<&str> = tokens[range.clone()].iter().map(|t| t.norm.as_str()).collect();
    let (mut i, mut n) = (0, 0);
    while i < words.len() {
        match duration_at(&words, i, lang) {
            Some((_, len)) => {
                n += 1;
                i += len;
            }
            None => i += 1,
        }
    }
    n
}

/// "pm", from "5 pm" as well as from "5pm".
fn half_of_day(token: &Token, lang: &LangPack) -> Option<Token> {
    let word = lang.time.am.iter().chain(&lang.time.pm).find(|half| token.norm.strip_suffix(half.as_str()).is_some_and(|rest| rest.is_empty() || rest.ends_with(|c: char| c.is_ascii_digit())))?;
    Some(Token { norm: word.clone(), orig: word.clone(), sep: false, stop: false })
}

/// What `words` say when all of them are about one kind of time.
fn only_kind(words: &[&str], lang: &LangPack) -> Option<Kind> {
    let found = scan(words, lang);
    if found.unclear.is_some() || !found.used.iter().all(|u| *u) {
        return None;
    }
    let e = found.expr;
    match (e.repeat, e.day, e.clock, e.period) {
        // "jeden Morgen" is one piece
        (Some(_), None, None, _) => Some(Kind::Repeat),
        (None, Some(_), None, None) => Some(Kind::Day),
        (None, None, Some(_), None) => Some(Kind::Clock),
        (None, None, None, Some(_)) => Some(Kind::Period),
        _ => None,
    }
}

fn runs(used: &[bool]) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    let mut from = 0;
    while from < used.len() {
        let to = (from..used.len()).find(|&i| used[i] != used[from]).unwrap_or(used.len());
        if used[from] {
            all.push(from..to);
        }
        from = to;
    }
    all
}
