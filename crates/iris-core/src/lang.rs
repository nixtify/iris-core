//! Language packs: every word the engine itself knows about a language, loaded from data.

use serde::Deserialize;
use std::collections::HashMap;

mod correction;
mod opening;
mod repeat;
pub use correction::CorrectionWords;
pub use repeat::RepeatWords;

#[derive(Debug, Clone, Deserialize)]
pub struct LangPack {
    pub code: String,
    pub numbers: Numbers,
    pub time: TimeWords,
    pub dialog: DialogWords,
    pub negation: Negation,
    pub correction: CorrectionWords,
    pub format: Format,
    #[serde(default)]
    pub messages: Messages,
    /// Words that tell a question or a request for knowledge from a command, when the network is unsure.
    #[serde(default)]
    pub nlu: NluWords,
    /// Spelling the speech recogniser gets wrong, repaired word by word before anything is matched.
    #[serde(default, rename = "repair")]
    pub repairs: Vec<RepairSource>,
    #[serde(skip)]
    pub repair_rx: Vec<(regex::Regex, String, bool)>,
    /// Rewrites of the whole text before it is split into words ("einkaufs liste" is one word).
    #[serde(default, rename = "normalize")]
    pub normalizers: Vec<RepairSource>,
    #[serde(skip)]
    pub normalize_rx: Vec<(regex::Regex, String)>,
}

/// Regular-expression alternatives (Unicode, case ignored), each matched at the start of a sentence unless a field says otherwise.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NluWords {
    /// Question words ("wer", "welche[rsnm]?").
    #[serde(default)]
    pub question: Vec<String>,
    /// Verbs that ask for knowledge without a question mark ("erzähl\w*", "explain").
    #[serde(default)]
    pub explain: Vec<String>,
    /// A polite word that may come before such a verb ("bitte").
    #[serde(default)]
    pub polite: Vec<String>,
    /// Words anywhere in a sentence about the battery that ask for its time, not only how full it is ("reicht", "until").
    #[serde(default)]
    pub battery_time: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RepairSource {
    pub re: String,
    pub to: String,
    /// Only for the word a sentence begins with, and never where whole texts are rewritten.
    #[serde(default)]
    pub opening: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Numbers {
    #[serde(default)]
    pub joiner: Option<String>,
    pub words: HashMap<String, i64>,
    #[serde(default)]
    pub tens: HashMap<String, i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TimeWords {
    pub in_words: Vec<String>,
    pub and_words: Vec<String>,
    pub clock_markers: Vec<String>,
    /// Those of them that a date can follow too ("ab 7. Dezember", but "um 8 März anrufen").
    pub date_markers: Vec<String>,
    pub oclock: Vec<String>,
    /// Between the time an alarm had and its new one: "von 7 auf 8".
    pub moved_to: Vec<String>,
    /// In front of how far an alarm moves: "um eine Stunde".
    pub moved_by: Vec<String>,
    pub half: Vec<String>,
    /// "before": the half hour before the named hour (German "halb fünf" = 4:30). "after": English "half past".
    pub half_means: String,
    pub quarter_past: Vec<String>,
    pub quarter_to: Vec<String>,
    pub past: Vec<String>,
    pub to: Vec<String>,
    pub am: Vec<String>,
    pub pm: Vec<String>,
    pub date_fillers: Vec<String>,
    pub date_joiners: Vec<String>,
    pub next_words: Vec<String>,
    pub every_words: Vec<String>,
    pub units: Units,
    /// Behind a number: and a half of the unit ("2 1/2 Minuten", "two and a half minutes").
    #[serde(default)]
    pub and_half: Vec<String>,
    /// At the end of a number word: and a half ("zwei" + "einhalb").
    #[serde(default)]
    pub half_suffix: Vec<String>,
    /// What can follow minutes said without their word ("um 7 30 an Oma"): anything else may be what the number counts.
    #[serde(default)]
    pub after_minutes: Vec<String>,
    /// "zur gleichen Zeit": the time was said earlier, which only a model can tell.
    #[serde(default)]
    pub same_time: Vec<String>,
    /// "heute", "tonight": the sentence is about today, so another day beside it may belong to something else.
    #[serde(default)]
    pub today_words: Vec<String>,
    /// What may stand behind the time of a request that is for later: "… um 5 löschen".
    #[serde(default)]
    pub later_tail: Vec<String>,
    pub fractions: HashMap<String, i64>,
    pub day_offsets: HashMap<String, i32>,
    #[serde(default)]
    pub period_after_day: HashMap<String, String>,
    pub weekdays: HashMap<String, u8>,
    pub months: HashMap<String, u8>,
    pub named: HashMap<String, String>,
    pub periods: Periods,
    pub repeat: RepeatWords,
    pub unknown: UnknownDay,
}

/// Days the language has words for but Iris cannot tell without a model. They are asked about.
#[derive(Debug, Clone, Deserialize)]
pub struct UnknownDay {
    /// A regular expression over the words that are not understood; its group `day` is the day.
    pub day: String,
    #[serde(skip)]
    pub day_rx: Option<regex::Regex>,
    /// A regular expression for a word that a request for an alarm may hold beside its time.
    pub plain: String,
    #[serde(skip)]
    pub plain_rx: Option<regex::Regex>,
    /// What the alarm is for begins with one of these ("zum Training", "damit …") and ends at the next word about time.
    pub purpose: Vec<String>,
    /// The words of a request for a reminder that never are what it is about: "Kannst du mich … erinnern".
    pub request: Vec<String>,
    /// The words in front of a day: behind the time, only what follows one of them is taken for one.
    pub lead: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Units {
    pub second: Vec<String>,
    pub minute: Vec<String>,
    pub hour: Vec<String>,
    pub day: Vec<String>,
    pub week: Vec<String>,
}

impl Units {
    /// Seconds in the unit this word names.
    pub fn seconds(&self, word: &str) -> Option<i64> {
        let has = |v: &Vec<String>| v.iter().any(|w| w == word);
        if has(&self.second) {
            Some(1)
        } else if has(&self.minute) {
            Some(60)
        } else if has(&self.hour) {
            Some(3600)
        } else if has(&self.day) {
            Some(86_400)
        } else if has(&self.week) {
            Some(604_800)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Periods {
    pub morning: Vec<String>,
    pub afternoon: Vec<String>,
    pub evening: Vec<String>,
    pub night: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DialogWords {
    pub fillers: Vec<String>,
    pub cancel: Vec<String>,
    #[serde(default)]
    pub undo: Vec<String>,
    /// Small words around a cancel word that do not change its meaning: "nein, abbrechen", "ok stopp".
    #[serde(default)]
    pub soft: Vec<String>,
    /// "Say that again": the last answer, read once more.
    #[serde(default)]
    pub say_again: Vec<String>,
    /// "Do that again": the last request, run once more.
    #[serde(default)]
    pub repeat: Vec<String>,
    pub yes: Vec<String>,
    pub no: Vec<String>,
    pub done: Vec<String>,
    /// Words that join two requests in one sentence ("und").
    #[serde(default)]
    pub joiners: Vec<String>,
    #[serde(default)]
    pub exception: ExceptionWords,
    /// What a sentence may begin with before it comes to the request, as the group `opening`: "Kein Problem, mach das Licht an".
    #[serde(default)]
    pub opening: Option<Pattern>,
    /// How the answer to "when?" or "how long?" may begin, besides with a time ("am besten …", "wie immer …"). What begins
    /// otherwise can be a new request.
    pub time_answer: Pattern,
    /// The same for words that lead to a time only when one follows ("how about …").
    pub time_offer: Pattern,
    /// Words that add nothing to a time: when only these stand next to it, the sentence is the answer ("Trag morgen um 9 ein").
    pub time_words: Vec<String>,
    /// Behind "an" or "to" these say when, or on what condition, and not what a reminder is about ("an diesem Abend", "daran, wenn …").
    pub not_about: Vec<String>,
}

/// How a language says "all of them, but not this one".
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ExceptionWords {
    /// Words that name an exception wherever they stand: "außer", "bis auf".
    pub words: Vec<String>,
    /// Words that do so only with one of `then` behind them: "alle Timer, Pizza nicht", "aber nicht die Pizza".
    pub first: Vec<String>,
    pub then: Vec<String>,
}

impl DialogWords {
    fn is(list: &[String], text: &str) -> bool {
        list.iter().any(|w| w == text)
    }
    pub fn is_cancel(&self, text: &str) -> bool {
        Self::is(&self.cancel, text)
    }
    /// Whether the words are a way of backing out: a cancel phrase, or several of them in a row ("stopp vergiss es"),
    /// with soft words ("nein", "ok") allowed around them.
    pub fn cancels(&self, words: &[String]) -> bool {
        fn covered(phrases: &[Vec<&str>], w: &[&str]) -> bool {
            if w.is_empty() {
                return true;
            }
            phrases.iter().any(|p| w.len() >= p.len() && w[..p.len()] == p[..] && covered(phrases, &w[p.len()..]))
        }
        let phrases: Vec<Vec<&str>> = self.cancel.iter().map(|c| c.split(' ').collect()).collect();
        let mut w: Vec<&str> = words.iter().map(String::as_str).collect();
        if !w.is_empty() && covered(&phrases, &w) {
            return true;
        }
        while w.first().is_some_and(|x| self.soft.iter().any(|s| s == x)) {
            w.remove(0);
        }
        while w.last().is_some_and(|x| self.soft.iter().any(|s| s == x)) {
            w.pop();
        }
        !w.is_empty() && covered(&phrases, &w)
    }

    /// Whether the text leaves something out of what it asks for ("alles außer Milch"). Not when the exception only stands in
    /// one of `titles` said word for word ("Außer Haus essen"), unless the text also speaks of all of them.
    pub fn has_exception(&self, text: &str, titles: &[&str]) -> bool {
        let words = |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
        let said = words(text);
        let in_title = |title: &&str| {
            let title = words(title);
            let at = said.windows(title.len().max(1)).position(|w| w == title)?;
            Some([&said[..at], &said[at + title.len()..]].concat().join(" "))
        };
        let of_all = said.iter().any(|w| self.exception.first.contains(w));
        self.leaves_out(text) && (of_all || !titles.iter().filter_map(in_title).any(|rest| !self.leaves_out(&rest)))
    }

    fn leaves_out(&self, text: &str) -> bool {
        let said = format!(" {text} ");
        let ends = |list: &[String], from: usize| list.iter().filter_map(|w| said[from..].find(&format!(" {w} ")).map(|at| from + at + w.len() + 1)).min();
        let e = &self.exception;
        ends(&e.words, 0).is_some() || ends(&e.first, 0).is_some_and(|behind| ends(&e.then, behind).is_some())
    }

    /// Whether the words are only a "no" ("nein", "nee").
    pub fn only_no(&self, words: &[String]) -> bool {
        !words.is_empty() && words.iter().all(|w| self.no.iter().any(|n| n == w))
    }

    pub fn is_say_again(&self, text: &str) -> bool {
        Self::is(&self.say_again, text)
    }
    pub fn is_repeat(&self, text: &str) -> bool {
        Self::is(&self.repeat, text)
    }
    pub fn is_undo(&self, text: &str) -> bool {
        Self::is(&self.undo, text)
    }
    pub fn is_yes(&self, text: &str) -> bool {
        Self::is(&self.yes, text)
    }
    pub fn is_no(&self, text: &str) -> bool {
        Self::is(&self.no, text)
    }
    pub fn is_done(&self, text: &str) -> bool {
        Self::is(&self.done, text)
    }
}

/// How the language says "not", as regular expressions over the normalised sentence (`Utterance::norm`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Negation {
    /// One negation word.
    pub word: Pattern,
    /// Phrases with such a word that deny nothing of the request ("vergiss nicht", "not only").
    pub harmless: Pattern,
    /// The same for a request that starts or makes something ("kannst du nicht einen Timer stellen").
    pub harmless_making: Pattern,
    /// A question why it has not been done, about what the app does: it is to be done ("Warum machst du das Licht nicht an").
    pub asks_why: Pattern,
    /// The same as `harmless` for a request that ends or deletes something ("ich brauche ihn nicht mehr").
    pub harmless_ending: Pattern,
    /// How a clause begins that is a request itself. A "not" in the clause before it is not about that request.
    pub request: Pattern,
    /// Words that begin what a request is about or for ("dass", "damit"). A "not" behind them belongs there.
    pub content: Pattern,
    /// A word that means what was named before ("stell ihn neu"). A request with it does not stand on its own.
    pub refers_back: Pattern,
    /// Words that may stand between "not" and the time it denies ("nicht schon um 7").
    pub before_time: Pattern,
    /// The end of a sentence that says not to start or make something ("den Timer nicht stellen").
    pub not_made: Pattern,
    /// A whole request that asks for something not to happen ("Ruf Anna nicht an").
    pub refused: Pattern,
    /// An answer that rules out what it names without a negation word ("Alles ohne die erste", "Vergiss die erste").
    pub not_this_one: Pattern,
    /// A clause that says why something is to be done ("…, ich höre nichts").
    pub reason: Pattern,
    /// Small words, and when it is to be ("gerade", "am Montag"), that say nothing about whether it is to be done.
    pub filler: Pattern,
    /// A clause that says what is to stay as it is ("Lass die Milch drauf, …").
    pub stays: Pattern,
    /// The end of a sentence that says the thing is not wanted ("eine Erinnerung ist nicht nötig").
    pub not_wanted: Pattern,
}

/// A regular expression in a language file, compiled when the file is read.
#[derive(Debug, Clone)]
pub struct Pattern(pub regex::Regex);

impl<'de> Deserialize<'de> for Pattern {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let source = String::deserialize(from)?;
        regex::Regex::new(&source).map(Self).map_err(|e| serde::de::Error::custom(format!("{source:?}: {e}")))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Format {
    pub clock: String,
    pub date: String,
    pub weekday_names: Vec<String>,
    pub month_names: Vec<String>,
    pub list_and: String,
}

impl Format {
    /// "Montag, Mittwoch und Freitag".
    pub fn list(&self, items: &[&str]) -> String {
        match items {
            [head @ .., last] if !head.is_empty() => format!("{} {} {last}", head.join(", "), self.list_and),
            _ => items.concat(),
        }
    }
}

/// Texts by key, with `{name}` placeholders. Plural forms are the keys `<key>.one` and `<key>.other`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(transparent)]
pub struct Messages(pub HashMap<String, String>);

impl Messages {
    /// The text for `key` with its placeholders filled. A missing key yields the key itself, so a gap is visible, not silent.
    /// The message as it stands, `None` when the language has none of that name.
    pub fn find(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    pub fn get(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut out = self.0.get(key).cloned().unwrap_or_else(|| format!("⟨{key}⟩"));
        for (name, value) in args {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }

    pub fn plural(&self, key: &str, n: i64, args: &[(&str, &str)]) -> String {
        let form = if n == 1 { "one" } else { "other" };
        let count = n.to_string();
        let mut all: Vec<(&str, &str)> = vec![("n", &count)];
        all.extend_from_slice(args);
        self.get(&format!("{key}.{form}"), &all)
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }
}

const DE: &str = include_str!("../../../lang/de.toml");
const EN: &str = include_str!("../../../lang/en.toml");
/// The language packs compiled in, by code.
pub(crate) const SOURCES: &[(&str, &str)] = &[("de", DE), ("en", EN)];

impl LangPack {
    pub fn from_toml(source: &str) -> Result<Self, toml::de::Error> {
        let mut pack: LangPack = toml::from_str(source)?;
        for r in &pack.normalizers {
            let re = regex::Regex::new(&r.re).map_err(|e| <toml::de::Error as serde::de::Error>::custom(format!("normalize {:?}: {e}", r.re)))?;
            pack.normalize_rx.push((re, r.to.clone()));
        }
        for r in &pack.repairs {
            let re = regex::Regex::new(&r.re).map_err(|e| <toml::de::Error as serde::de::Error>::custom(format!("repair {:?}: {e}", r.re)))?;
            pack.repair_rx.push((re, r.to.clone(), r.opening));
        }
        if let Some(other) = &pack.time.repeat.other {
            let re = regex::Regex::new(other).map_err(|e| <toml::de::Error as serde::de::Error>::custom(format!("time.repeat.other: {e}")))?;
            pack.time.repeat.other_rx = Some(re);
        }
        let compile = |name: &str, re: &str| regex::Regex::new(re).map_err(|e| <toml::de::Error as serde::de::Error>::custom(format!("time.unknown.{name}: {e}")));
        pack.time.unknown.day_rx = Some(compile("day", &pack.time.unknown.day)?);
        pack.time.unknown.plain_rx = Some(compile("plain", &pack.time.unknown.plain)?);
        Ok(pack)
    }

    /// The text with the language's whole-text rewrites applied.
    pub fn normalize(&self, text: &str) -> String {
        self.normalize_rx.iter().fold(text.to_string(), |t, (re, to)| re.replace_all(&t, to.as_str()).into_owned())
    }

    /// One normalised word with the language's repairs applied; `opening`: the sentence begins with it.
    pub fn repair(&self, word: &str, opening: bool) -> String {
        self.repair_rx.iter().filter(|(_, _, first)| opening || !first).fold(word.to_string(), |w, (re, to, _)| re.replace(&w, to.as_str()).into_owned())
    }

    /// The packs compiled into the engine. More can be added at run time with [`LangPack::from_toml`].
    pub fn builtin() -> Vec<LangPack> {
        [DE, EN].iter().map(|s| Self::from_toml(s).expect("built-in language pack is valid")).collect()
    }

    /// The number a token names: digits ("15", "3rd"), a number word, or a joined compound ("einundzwanzig").
    pub fn number(&self, token: &str) -> Option<i64> {
        let digits = token.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) && (digits.len() == token.len() || token.len() - digits.len() <= 2) {
            return digits.parse().ok();
        }
        if let Some(v) = self.numbers.words.get(token).or_else(|| self.numbers.tens.get(token)) {
            return Some(*v);
        }
        let joiner = self.numbers.joiner.as_deref()?;
        let at = token.find(joiner)?;
        let unit = self.numbers.words.get(&token[..at])?;
        let tens = self.numbers.tens.get(&token[at + joiner.len()..])?;
        (1..10).contains(unit).then_some(unit + tens)
    }

    /// The number starting at `tokens[i]` and how many tokens it spans ("twenty one" spans two).
    pub fn number_at(&self, tokens: &[&str], i: usize) -> Option<(i64, usize)> {
        let first = self.number(tokens.get(i)?)?;
        if self.numbers.tens.contains_key(tokens[i]) {
            if let Some(unit) = tokens.get(i + 1).and_then(|t| self.numbers.words.get(*t)) {
                if (1..10).contains(unit) {
                    return Some((first + unit, 2));
                }
            }
        }
        Some((first, 1))
    }

    /// How many tokens the longest of `phrases` covers at `tokens[i]`, if any matches there.
    pub fn phrase_at(tokens: &[&str], i: usize, phrases: &[String]) -> Option<usize> {
        phrases
            .iter()
            .filter_map(|p| {
                let words: Vec<&str> = p.split(' ').collect();
                (tokens.len() >= i + words.len() && tokens[i..i + words.len()] == words[..]).then_some(words.len())
            })
            .max()
    }

    /// Like [`Self::phrase_at`] for a phrase-to-value table: the value and the tokens covered.
    pub fn lookup_at<'a, V>(tokens: &[&str], i: usize, table: &'a HashMap<String, V>) -> Option<(&'a V, usize)> {
        table
            .iter()
            .filter_map(|(p, v)| {
                let words: Vec<&str> = p.split(' ').collect();
                (tokens.len() >= i + words.len() && tokens[i..i + words.len()] == words[..]).then_some((v, words.len()))
            })
            .max_by_key(|(_, n)| *n)
    }
}
