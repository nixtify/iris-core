//! "Weck mich um 7, nein, lieber um 8": the request as it is meant, with the time that was said last.
//!
//! Only the time of a request is corrected, and only when the result says exactly what it should. Everything else a "no" can
//! take back ("an Oma, nein, an Opa") is reported as unclear.

mod times;

use crate::lang::LangPack;
use crate::text::{Token, Utterance};
use std::ops::Range;
use times::{number_as_time, Times};

/// What a sentence with a correction in it means.
pub(crate) enum Correction {
    /// The request with what was said last.
    Meant(Vec<Token>),
    /// Something is taken back, and it is not clear what is meant instead.
    Unclear,
}

/// What the skills say about a request.
pub(crate) trait Requests {
    /// Whether both ask for the same thing, whatever their times are.
    fn same(&self, a: &str, b: &str) -> bool;
    /// Whether this is a request.
    fn is_request(&self, words: &str) -> bool;
}

/// Words that say that what stands before them was wrong.
struct Mark {
    words: Range<usize>,
    /// It says so for certain. The others count only when a time stands behind them.
    sure: bool,
    /// It stands apart from the rest of the sentence, behind or before a comma.
    apart: bool,
}

/// Reads the corrections in `utt`, `None` when there is none.
pub(crate) fn read(utt: &Utterance, lang: &LangPack, requests: &dyn Requests) -> Option<Correction> {
    let marks = marks(utt, lang);
    let first = marks.first()?;
    let mut meant = utt.tokens[..first.words.start].to_vec();
    let mut corrected = false;
    for (i, mark) in marks.iter().enumerate() {
        let to = marks.get(i + 1).map_or(utt.len(), |next| next.words.start);
        let said = &utt.tokens[mark.words.end..to];
        if meant.is_empty() {
            // "Nein, stell einen Timer": the "no" answers something else and is no part of the request
            // "No reminder at 7", without a comma, is the opposite of a request
            let ends = utt.tokens[mark.words.end - 1].sep;
            let own = mark.sure && (ends || starts_request(said, lang)) && requests.is_request(&joined(said));
            if !own {
                return None;
            }
            meant = said.to_vec();
            corrected = true;
            continue;
        }
        match replaced(&meant, said, lang, requests) {
            Some(new) if mark.sure || mark.apart || ends_in_time(&meant, lang) => {
                meant = new;
                corrected = true;
            }
            _ if mark.sure && mark.apart => return Some(Correction::Unclear),
            _ => meant.extend_from_slice(&utt.tokens[mark.words.start..to]),
        }
    }
    corrected.then_some(Correction::Meant(meant))
}

/// The request `before` with the time of `utt`, a sentence that only corrects it ("Nein, lieber um 8").
pub(crate) fn afterwards(before: &Utterance, utt: &Utterance, lang: &LangPack) -> Option<Vec<Token>> {
    let marks = marks(utt, lang);
    let last = marks.last().filter(|_| marks[0].words.start == 0)?;
    with_time(&before.tokens, &utt.tokens[last.words.end..], lang)
}

/// The tokens as a sentence.
pub(crate) fn sentence(tokens: &[Token]) -> String {
    tokens.iter().map(|t| if t.sep { format!("{},", t.orig) } else { t.orig.clone() }).collect::<Vec<_>>().join(" ")
}

fn marks(utt: &Utterance, lang: &LangPack) -> Vec<Mark> {
    let words = &lang.correction;
    let mut found: Vec<Mark> = Vec::new();
    let all = [(&words.marker, true), (&words.soft, false)].into_iter().flat_map(|(p, sure)| p.0.find_iter(&utt.norm).map(move |m| (m.range(), sure)));
    let mut all: Vec<(Range<usize>, bool)> = all.map(|(bytes, sure)| (utt.token_range(bytes), sure)).collect();
    all.sort_by_key(|(words, _)| (words.start, words.end));
    for (range, sure) in all {
        let apart = range.start == 0 || utt.tokens[range.start - 1].sep || utt.tokens[range.end - 1].sep;
        match found.last_mut().filter(|last| range.start <= last.words.end) {
            Some(last) => {
                last.words.end = last.words.end.max(range.end);
                last.sure |= sure;
                last.apart |= apart;
            }
            None => found.push(Mark { words: range, sure, apart }),
        }
    }
    found.retain(|m| m.words.start == 0 || !words.said.0.is_match(&utt.tokens[m.words.start - 1].norm));
    let goes_on = |m: &Mark| !utt.tokens[m.words.end - 1].sep && utt.tokens.get(m.words.end).is_some_and(|t| words.goes_on.as_ref().is_some_and(|p| p.0.is_match(&t.norm)));
    found.retain(|m| !goes_on(m));
    found
}

/// `before` as `said` corrects it.
fn replaced(before: &[Token], said: &[Token], lang: &LangPack, requests: &dyn Requests) -> Option<Vec<Token>> {
    if let Some(new) = with_time(before, said, lang) {
        return Some(new);
    }
    let bare = |words: &str| lang.correction.bare.0.is_match(words);
    let (head, tail) = (Times::of(before, lang)?, Times::of(said, lang)?);
    let (kept, rest) = (joined(&head.others(before, lang)), tail.others(said, lang));
    let more = joined(&rest);
    // "…, nein, weck mich um 8": the same request with another time
    if !tail.is_empty() && bare(&more) && requests.same(&joined(before), &joined(said)) {
        return head.with(before, &tail, said, lang);
    }
    // "…, nein, stell einen Timer auf 5 Minuten": another one
    if starts_request(said, lang) && requests.is_request(&joined(said)) {
        return Some(said.to_vec());
    }
    // "um 18 Uhr, nein, um 19 Uhr an Oma": what it is about follows, or is said once more
    let behind = !tail.is_empty() && said[said.len() - rest.len()..].iter().zip(&rest).all(|(a, b)| a.norm == b.norm);
    if !behind {
        return None;
    }
    let mut new = head.with(before, &tail, said, lang)?;
    if !format!(" {kept} ").contains(&format!(" {more} ")) {
        if !bare(&kept) {
            return None;
        }
        new.extend(rest);
    }
    Some(new)
}

/// `before` with the time in `said`, when nothing else is in it.
fn with_time(before: &[Token], said: &[Token], lang: &LangPack) -> Option<Vec<Token>> {
    let said: Vec<Token> = said.iter().filter(|t| !lang.correction.fill.0.is_match(&t.norm)).cloned().collect();
    let head = Times::of(before, lang)?;
    // "auf 5 Minuten, nein, auf 10": minutes
    let said = number_as_time(&said, before, &head, lang).unwrap_or(said);
    let tail = Times::of(&said, lang)?;
    if tail.is_empty() || !tail.others(&said, lang).is_empty() {
        return None;
    }
    head.with(before, &tail, &said, lang)
}

fn ends_in_time(words: &[Token], lang: &LangPack) -> bool {
    Times::of(words, lang).is_some_and(|times| times.end() == Some(words.len()))
}

fn starts_request(words: &[Token], lang: &LangPack) -> bool {
    lang.negation.request.0.is_match(&joined(words))
}

fn joined(words: &[Token]) -> String {
    words.iter().map(|t| t.norm.as_str()).collect::<Vec<_>>().join(" ")
}
