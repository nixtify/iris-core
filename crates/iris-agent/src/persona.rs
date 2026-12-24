//! Who Iris is and how she speaks: the persona pack (`personas/<id>/`, personas/README.md), data like language is.
//!
//! A pack is `persona.toml` (name, form of address, its [`Dial`]s, the bounds of the later disposition, placeholders
//! for voice and avatar) and one `persona.<code>.md` per language, the text that opens the system instruction
//! ([`crate::prompt`]). A language without its own text gets the English one. A turn speaks as a [`Character`]: a pack
//! with the position of each dial.
//!
//! The core is fixed (docs/adr/0008, decision 17): this module only reads. The shipped packs are compiled in by build.rs and
//! handed out without setters; no file path to them exists at run time, and no tool or module reaches them
//! (`tests/persona_read_only.rs`). The packs the user imported are in [`imported`]; both go through one check ([`read`]).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use toml::Value;

mod character;
mod choice;
mod dial;
mod fault;
mod fields;
pub mod imported;
mod letters;
mod read;

pub use character::{Character, NoSuchChoice};
pub use choice::{Fallback, Part};
pub use dial::{Bounds, Dial, Step};
pub use fault::{Fault, Place, Problem};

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
    /// Most characters of a name and of an id (of a pack or a dial).
    pub max_name: usize,
    pub max_id: usize,
    pub dials: Bounds,
    pub import: imported::Limits,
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

impl Address {
    /// Its name in a pack and in a choice.
    pub fn code(self) -> &'static str {
        match self {
            Self::Informal => "informal",
            Self::Formal => "formal",
        }
    }
}

/// The bounds of the disposition (roadmap C4): how far its values may move from their baseline and how many
/// sentences it may hold. Read and checked, without effect until the disposition exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    imported: bool,
}

/// Why a shipped pack was refused: everything that is wrong in it. `pack` is its directory.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("persona pack {pack}:\n{}", fault::list(faults))]
pub struct Refused {
    pub pack: String,
    pub faults: Vec<Fault>,
}

impl Persona {
    /// Reads and checks the shipped pack of directory `dir`: its `persona.toml` and its texts as `(code, text)`.
    pub fn parse(dir: &str, toml: &str, texts: &[(&str, &str)], config: &Config) -> Result<Self, Refused> {
        let refused = |faults| Refused { pack: dir.to_string(), faults };
        let mut table = read::table(toml).map_err(refused)?;
        let own = texts.iter().map(|(code, text)| (code.to_string(), Value::String(text.to_string()))).collect();
        if table.insert("text".into(), Value::Table(own)).is_some() {
            // the text of a shipped pack is in persona.<code>.md, where it can be read as text
            return Err(refused(vec![Place::default().field("text").is(Problem::Unknown)]));
        }
        read::pack(table, config, |id| (id != dir).then_some(Problem::Directory)).map_err(refused)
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

    /// Whether the user imported it. Then its text is the words of a stranger, and a turn that speaks as it begins as one
    /// that has read such words ([`crate::Agent::informed`]).
    pub fn imported(&self) -> bool {
        self.imported
    }

    /// The languages with their own text, [`FALLBACK`] among them.
    pub fn languages(&self) -> impl Iterator<Item = &str> {
        self.texts.keys().map(String::as_str)
    }

    /// The pack's own text for `lang`, without its dials ([`Character::text`]), trimmed; the English one for a language the
    /// pack has no text for.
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

/// The packs compiled in, checked; not the imported ones. A pack in `personas/` that does not pass stops the program with
/// its error, as an invalid module does; the tests load every pack, so such a pack does not get past CI.
pub fn all() -> &'static [Arc<Persona>] {
    static ALL: OnceLock<Vec<Arc<Persona>>> = OnceLock::new();
    ALL.get_or_init(|| SOURCES.iter().map(|s| Arc::new(Persona::parse(s.dir, s.toml, s.texts, config()).unwrap_or_else(|e| panic!("{e}")))).collect())
}

/// The compiled-in pack `id`.
pub fn get(id: &str) -> Option<&'static Arc<Persona>> {
    all().iter().find(|p| p.id == id)
}

/// The pack the agent speaks as ([`Config::standard`]).
pub fn standard() -> &'static Arc<Persona> {
    get(&config().standard).unwrap_or_else(|| panic!("personas/config.toml: no pack `{}` in personas/", config().standard))
}

#[cfg(test)]
#[path = "persona_tests.rs"]
pub(crate) mod tests;
