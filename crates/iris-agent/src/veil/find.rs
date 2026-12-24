//! Where something private stands in a text: account numbers, mail addresses and phone numbers by their form, contacts
//! and places by the names the phone gave.

use super::spelling::{end_of, first_word, in_word, letters, Spelling};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::OnceLock;
use unicode_normalization::char::is_combining_mark;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Contact,
    Place,
    /// A phone or account number, or a mail address.
    Number,
}

/// Fewest characters of a part of a name ("Anna" of "Anna Müller") that is hidden on its own.
const PART_CHARS: usize = 3;
/// Fewest characters of a whole name. A single letter would hide the word "a".
const NAME_CHARS: usize = 2;
/// Fewest digits of a phone number.
const PHONE_DIGITS: usize = 7;

struct Name {
    /// Its letters by [`Spelling::Same`].
    same: Vec<char>,
    /// Its letters by [`Spelling::Similar`].
    similar: Vec<char>,
    /// It has several words, such as a first and a last name.
    several: bool,
    kind: Kind,
}

impl Name {
    /// Whether `text`, a spelling like this name, means it. One that only [`Spelling::Similar`] makes equal can be an
    /// ordinary word: with a contact "Weiss", "ich weiß" is none. It counts when it is written like a name, with a capital
    /// letter, or when it is a name of several words.
    fn is_meant_by(&self, text: &str) -> bool {
        self.several || text.starts_with(char::is_uppercase) || letters(text, Spelling::Same).eq(self.same.iter().copied())
    }
}

pub(super) struct Finder {
    /// By their [`first_word`], longest first. A phone can know thousands of contacts.
    names: HashMap<String, Vec<Name>>,
    endings: &'static [String],
}

impl Finder {
    /// `small`: words that are no name on their own ("von"). `endings`: what a name may end with in a sentence and still
    /// be the name (the s of "Annas").
    pub fn new(contacts: &[String], places: &[String], small: &[String], endings: &'static [String]) -> Self {
        let mut finder = Self { names: HashMap::new(), endings };
        let mut known = HashSet::new();
        let small: HashSet<String> = small.iter().map(|w| first_word(w)).collect();
        for (kind, names) in [(Kind::Contact, contacts), (Kind::Place, places)] {
            for name in names {
                finder.add(name.trim(), NAME_CHARS, kind, &mut known);
                for part in name.split(|c: char| c.is_whitespace() || c == '-') {
                    let part = part.trim_matches(|c: char| !in_word(c));
                    if !small.contains(&letters(part, Spelling::Similar).collect::<String>()) {
                        finder.add(part, PART_CHARS, kind, &mut known);
                    }
                }
            }
        }
        finder.names.values_mut().for_each(|names| names.sort_by_key(|n| std::cmp::Reverse(n.similar.len())));
        finder
    }

    /// Something without a letter is no name: a contact "Abi 2026" must not hide the year of every date.
    fn add(&mut self, name: &str, least: usize, kind: Kind, known: &mut HashSet<Vec<char>>) {
        if name.chars().filter(|c| !is_combining_mark(*c)).count() < least || !name.chars().any(char::is_alphabetic) {
            return;
        }
        let same: Vec<char> = letters(name, Spelling::Same).collect();
        if known.insert(same.clone()) {
            let several = name.contains(|c: char| c.is_whitespace() || c == '-');
            self.names.entry(first_word(name)).or_default().push(Name { same, similar: letters(name, Spelling::Similar).collect(), several, kind });
        }
    }

    /// Everything private in `text`, in its order and without overlaps.
    pub fn find(&self, text: &str) -> Vec<(Range<usize>, Kind)> {
        let numbers = identifiers(text);
        let mut found = Vec::new();
        let mut at = 0;
        for number in numbers {
            self.names_in(text, at..number.start, &mut found);
            at = number.end;
            found.push((number, Kind::Number));
        }
        self.names_in(text, at..text.len(), &mut found);
        found
    }

    fn names_in(&self, text: &str, range: Range<usize>, found: &mut Vec<(Range<usize>, Kind)>) {
        let mut at = range.start;
        let mut before = text[..at].chars().next_back();
        while let Some(c) = text[at..range.end].chars().next() {
            let name = if before.is_some_and(in_word) { None } else { self.name_at(text, at..range.end) };
            let end = match name {
                Some((end, kind)) => {
                    found.push((at..end, kind));
                    end
                }
                None => at + c.len_utf8(),
            };
            before = text[..end].chars().next_back();
            at = end;
        }
    }

    /// The longest name that begins at the start of `range` and ends within it, at the end of a word.
    fn name_at(&self, text: &str, range: Range<usize>) -> Option<(usize, Kind)> {
        let rest = &text[range.clone()];
        let word = first_word(rest);
        let words = self.endings.iter().filter_map(|e| word.strip_suffix(e.as_str())).chain([word.as_str()]);
        let longest = |names: &Vec<Name>| {
            names.iter().find_map(|name| {
                let end = end_of(&name.similar, rest)?;
                let fits = self.word_ends(&text[range.start + end..]) && name.is_meant_by(&rest[..end]);
                fits.then_some((range.start + end, name.kind))
            })
        };
        words.filter_map(|w| longest(self.names.get(w)?)).max_by_key(|(end, _)| *end)
    }

    fn word_ends(&self, rest: &str) -> bool {
        let ends = |rest: &str| !rest.chars().next().is_some_and(in_word);
        ends(rest) || self.endings.iter().any(|e| rest.get(..e.len()).is_some_and(|r| r.eq_ignore_ascii_case(e)) && ends(&rest[e.len()..]))
    }
}

/// Account numbers, mail addresses and phone numbers, in the order of the text.
fn identifiers(text: &str) -> Vec<Range<usize>> {
    static FORMS: OnceLock<[Regex; 2]> = OnceLock::new();
    let forms = FORMS.get_or_init(|| {
        [r"\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]{4}){2,7}(?: ?[A-Z0-9]{1,4})?\b", r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+"].map(|r| Regex::new(r).expect("valid pattern"))
    });
    let mut found: Vec<Range<usize>> = Vec::new();
    for form in forms {
        for m in form.find_iter(text) {
            if found.iter().all(|f| m.end() <= f.start || f.end <= m.start()) {
                found.push(m.range());
            }
        }
    }
    found.sort_by_key(|f| f.start);
    let mut phones = Vec::new();
    let mut at = 0;
    for gap_end in found.iter().map(|f| f.start).chain([text.len()]).collect::<Vec<_>>() {
        phones_in(text, at..gap_end, &mut phones);
        at = found.iter().find(|f| f.start == gap_end).map_or(gap_end, |f| f.end);
    }
    found.extend(phones);
    found.sort_by_key(|f| f.start);
    found
}

/// Phone numbers: digits with spaces, brackets, slashes and dashes between them. Dates, times and decimals are none.
fn phones_in(text: &str, range: Range<usize>, found: &mut Vec<Range<usize>>) {
    static DATE: OnceLock<Regex> = OnceLock::new();
    let date = DATE.get_or_init(|| {
        let (year, month, day) = (r"(?:19|20)\d\d", r"(?:0?[1-9]|1[0-2])", r"(?:0?[1-9]|[12]\d|3[01])");
        Regex::new(&format!(r"\b(?:{year}[-/]{month}[-/]{day}|\d{{1,2}}[-/]\d{{1,2}}[-/](?:{year}|\d\d))\b")).expect("valid pattern")
    });
    let bytes = text.as_bytes();
    let part = |b: u8| b.is_ascii_digit() || b" ()/-".contains(&b);
    let mut at = range.start;
    while at < range.end {
        if !part(bytes[at]) {
            at += 1;
            continue;
        }
        let start = at;
        while at < range.end && part(bytes[at]) {
            at += 1;
        }
        let run = &text[start..at];
        // a date stands on its own: in 0176-12-12-26 there is none
        let joined = |i: Option<usize>| i.and_then(|i| run.as_bytes().get(i)).is_some_and(|b| b"-/".contains(b));
        let mut from = start;
        for d in date.find_iter(run).filter(|d| !joined(d.start().checked_sub(1)) && !joined(Some(d.end()))) {
            found.extend(phone(bytes, from..start + d.start()));
            from = start + d.end();
        }
        found.extend(phone(bytes, from..at));
    }
}

/// The phone number in a run of digits and separators, when it has enough digits.
fn phone(bytes: &[u8], run: Range<usize>) -> Option<Range<usize>> {
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    let mut start = run.clone().find(|i| digit(*i))?;
    let mut end = run.clone().rfind(|i| digit(*i))? + 1;
    // the 30 of 18:30 and the 5 of 2,5 belong to what stands before them
    if start == run.start && start >= 2 && b":.,".contains(&bytes[start - 1]) && digit(start - 2) {
        start = (start..end).find(|i| !digit(*i))?;
        start = (start..end).find(|i| digit(*i))?;
    }
    // and the 18 of 18:30 to what follows
    if end == run.end && bytes.get(end) == Some(&b':') && digit(end + 1) {
        end = (start..end).rfind(|i| !digit(*i))?;
        end = (start..end).rfind(|i| digit(*i))? + 1;
    }
    if (start..end).filter(|i| digit(*i)).count() < PHONE_DIGITS {
        return None;
    }
    if start > 0 && bytes[start - 1] == b'+' {
        start -= 1;
    }
    Some(start..end)
}
