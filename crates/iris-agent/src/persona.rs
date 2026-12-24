//! Who Iris is and how she speaks: the persona pack (`personas/<id>/`, personas/README.md), data like language is.
//!
//! A pack is `persona.toml` (name, form of address, its [`Dial`]s, the bounds of the later disposition, placeholders
//! for voice and avatar) and one `persona.<code>.md` per language, the text that opens the system instruction
//! ([`crate::prompt`]). A language without its own text gets the English one. A turn speaks as a [`Character`]: a pack
//! with the position of each dial.
//!
//! The core is fixed (docs/adr/0008, decision 17): this module only reads. The packs are compiled in by build.rs and
//! handed out as `&'static` values without setters; no file path to them exists at run time, and no tool or module
//! reaches them (`tests/persona_read_only.rs`). An imported pack (roadmap C6) goes through the same [`Persona::parse`].

use crate::tokens;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

mod character;
mod choice;
mod dial;

pub use character::{Character, NoSuchChoice};
pub use choice::{Fallback, Part};
pub use dial::{Bounds, Dial, Problem, Step};

/// The language every pack must have and every other language falls back to.
pub const FALLBACK: &str = "en";
/// The widest bounds a pack may give its disposition.
pub const MAX_DISPOSITION_STEPS: u8 = 3;
pub const MAX_DISPOSITION_SENTENCES: u8 = 5;

const CONFIG: &str = include_str!("../../../personas/config.toml");

/// One compiled-in pack as build.rs found it.
pub struct Source {
    pub dir: &'static str,
    pub toml: &'static str,
    /// `(language code, text of persona.<code>.md)`.
    pub texts: &'static [(&'static str, &'static str)],
}

include!(concat!(env!("OUT_DIR"), "/personas.rs"));

/// What holds for every pack (`personas/config.toml`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The pack the agent speaks as until the user can choose one.
    pub standard: String,
    /// Most estimated tokens ([`tokens::estimate`]) of one `persona.<code>.md` with the longest text of every dial.
    pub max_tokens: usize,
    pub dials: Bounds,
}

/// How the persona addresses the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Address {
    /// du, tu
    Informal,
    /// Sie, vous
    Formal,
}

/// The bounds of the disposition (roadmap C4): how far its values may move from their baseline and how many
/// sentences it may hold. Read and checked, without effect until the disposition exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Disposition {
    pub steps: u8,
    pub sentences: u8,
}

impl Default for Disposition {
    fn default() -> Self {
        Self { steps: 1, sentences: 2 }
    }
}

/// A checked persona pack.
#[derive(Debug, Clone, PartialEq)]
pub struct Persona {
    id: String,
    name: String,
    address: Address,
    dials: Vec<Dial>,
    disposition: Disposition,
    voice: Option<String>,
    avatar: Option<String>,
    texts: BTreeMap<String, String>,
    /// Per language: [`Persona::tokens_max`].
    tokens_max: BTreeMap<String, usize>,
}

/// Why a pack was refused. `pack` is its directory.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("{pack}: persona.toml: {message}")]
    Toml { pack: String, message: String },
    #[error("{pack}: persona.toml lacks `{field}`")]
    Missing { pack: String, field: &'static str },
    #[error("{pack}: persona.toml: `{field}` is {value}, allowed are 0 to {max}")]
    Range { pack: String, field: &'static str, value: u8, max: u8 },
    #[error("{pack}: persona.toml: `{field}` is empty")]
    Empty { pack: String, field: &'static str },
    #[error("{pack}: persona.toml: id `{id}` is not the name of its directory")]
    Id { pack: String, id: String },
    #[error("{pack}: `languages` lacks \"{FALLBACK}\", the language every other one falls back to")]
    NoFallback { pack: String },
    #[error("{pack}: `languages` names \"{code}\", but persona.{code}.md is missing")]
    MissingText { pack: String, code: String },
    #[error("{pack}: persona.{code}.md is not named in `languages`")]
    Unlisted { pack: String, code: String },
    #[error("{pack}: persona.{code}.md is empty")]
    EmptyText { pack: String, code: String },
    /// `with`: the step of each dial that has the longest text, `id step`; empty for a pack without dials.
    #[error("{pack}: persona.{code}.md with the longest step of each dial ({with}) has about {tokens} tokens, at most {max} are allowed")]
    TooLong { pack: String, code: String, with: String, tokens: usize, max: usize },
    /// `at`: the dial, the step and the field.
    #[error("{pack}: persona.toml: {at} {problem}")]
    Dial { pack: String, at: String, problem: Problem },
}

/// `persona.toml` as written; every field is checked by [`Persona::parse`].
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    id: Option<String>,
    name: Option<String>,
    address: Option<Address>,
    #[serde(default)]
    dial: Vec<dial::RawDial>,
    #[serde(default)]
    disposition: Disposition,
    voice: Option<String>,
    avatar: Option<String>,
    languages: Option<Vec<String>>,
}

impl Persona {
    /// Reads and checks the pack of directory `dir`: its `persona.toml` and its texts as `(code, text)`.
    pub fn parse(dir: &str, toml: &str, texts: &[(&str, &str)], config: &Config) -> Result<Self, Error> {
        let pack = || dir.to_string();
        let raw: Raw = toml::from_str(toml).map_err(|e| Error::Toml { pack: pack(), message: e.message().to_string() })?;
        let missing = |field| Error::Missing { pack: pack(), field };
        let id = raw.id.ok_or_else(|| missing("id"))?;
        let name = raw.name.ok_or_else(|| missing("name"))?;
        let address = raw.address.ok_or_else(|| missing("address"))?;
        let languages = raw.languages.ok_or_else(|| missing("languages"))?;
        if id != dir {
            return Err(Error::Id { pack: pack(), id });
        }
        for (field, value) in [("name", Some(&name)), ("voice", raw.voice.as_ref()), ("avatar", raw.avatar.as_ref())] {
            if value.is_some_and(|v| v.trim().is_empty()) {
                return Err(Error::Empty { pack: pack(), field });
            }
        }
        for (field, value, max) in [
            ("disposition.steps", raw.disposition.steps, MAX_DISPOSITION_STEPS),
            ("disposition.sentences", raw.disposition.sentences, MAX_DISPOSITION_SENTENCES),
        ] {
            if value > max {
                return Err(Error::Range { pack: pack(), field, value, max });
            }
        }
        if !languages.iter().any(|l| l == FALLBACK) {
            return Err(Error::NoFallback { pack: pack() });
        }
        if let Some((code, _)) = texts.iter().find(|(code, _)| !languages.iter().any(|l| l == code)) {
            return Err(Error::Unlisted { pack: pack(), code: code.to_string() });
        }
        let mut checked = BTreeMap::new();
        for code in &languages {
            let text = texts.iter().find(|(c, _)| c == code).map(|(_, t)| t.trim()).ok_or_else(|| Error::MissingText { pack: pack(), code: code.clone() })?;
            if text.is_empty() {
                return Err(Error::EmptyText { pack: pack(), code: code.clone() });
            }
            checked.insert(code.clone(), text.to_string());
        }
        let dials = dial::check(raw.dial, &languages, config).map_err(|(at, problem)| Error::Dial { pack: pack(), at, problem })?;
        let mut tokens_max = BTreeMap::new();
        for (code, text) in &checked {
            // every position of the dials must fit, so the longest one of each counts
            let longest: Vec<(&Dial, usize)> = dials.iter().map(|d| (d, d.longest(code))).collect();
            let tokens = tokens::estimate(&character::lines(text, longest.iter().map(|(d, n)| d.steps()[*n].text(code))));
            if tokens > config.max_tokens {
                let with = longest.iter().map(|(d, n)| format!("{} {n}", d.id())).collect::<Vec<_>>().join(", ");
                return Err(Error::TooLong { pack: pack(), code: code.clone(), with, tokens, max: config.max_tokens });
            }
            tokens_max.insert(code.clone(), tokens);
        }
        Ok(Self { id, name, address, dials, disposition: raw.disposition, voice: raw.voice, avatar: raw.avatar, texts: checked, tokens_max })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn address(&self) -> Address {
        self.address
    }

    /// The dials in the order of the pack; none for a pack without them.
    pub fn dials(&self) -> &[Dial] {
        &self.dials
    }

    pub fn disposition(&self) -> Disposition {
        self.disposition
    }

    /// A placeholder for the later voice; without effect.
    pub fn voice(&self) -> Option<&str> {
        self.voice.as_deref()
    }

    /// A placeholder for the later avatar; without effect.
    pub fn avatar(&self) -> Option<&str> {
        self.avatar.as_deref()
    }

    /// The languages with their own text, [`FALLBACK`] among them.
    pub fn languages(&self) -> impl Iterator<Item = &str> {
        self.texts.keys().map(String::as_str)
    }

    /// The pack's own text for `lang`, without its dials ([`Character::text`]), trimmed; the English one for a language the pack has no text for.
    pub fn text(&self, lang: &str) -> &str {
        self.texts.get(lang).unwrap_or_else(|| &self.texts[FALLBACK])
    }

    /// The most estimated tokens this character takes in `lang`, whatever its dials say: the number the budget was checked
    /// with, its text and the longest step of each dial.
    pub fn tokens_max(&self, lang: &str) -> usize {
        self.tokens_max.get(lang).copied().unwrap_or_else(|| self.tokens_max[FALLBACK])
    }
}

/// The rules of every pack, from `personas/config.toml`.
pub fn config() -> &'static Config {
    static CONFIG_VALUE: OnceLock<Config> = OnceLock::new();
    CONFIG_VALUE.get_or_init(|| toml::from_str(CONFIG).expect("personas/config.toml is valid"))
}

/// The packs compiled in, checked. A pack in `personas/` that does not pass stops the program with its error, as an
/// invalid module does; the tests load every pack, so such a pack does not get past CI.
pub fn all() -> &'static [Persona] {
    static ALL: OnceLock<Vec<Persona>> = OnceLock::new();
    ALL.get_or_init(|| SOURCES.iter().map(|s| Persona::parse(s.dir, s.toml, s.texts, config()).unwrap_or_else(|e| panic!("{e}"))).collect())
}

/// The compiled-in pack `id`.
pub fn get(id: &str) -> Option<&'static Persona> {
    all().iter().find(|p| p.id == id)
}

/// The pack the agent speaks as ([`Config::standard`]).
pub fn standard() -> &'static Persona {
    get(&config().standard).unwrap_or_else(|| panic!("personas/config.toml: no pack `{}` in personas/", config().standard))
}

#[cfg(test)]
#[path = "persona_tests.rs"]
pub(crate) mod tests;
