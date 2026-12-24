//! What is wrong in a persona pack, and where. A pack is written by hand or by an AI, so every mistake is named at once,
//! each with its place and as data: the app words it in the user's language.

use super::letters;
use serde::Serialize;
use std::fmt;

/// Most characters of a name that a pack made up (an unknown field, a language) in a fault.
const MAX_QUOTED: usize = 40;

/// One mistake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fault {
    #[serde(flatten)]
    pub at: Place,
    #[serde(flatten)]
    pub problem: Problem,
}

/// Where: each part only as far as there is one. Without any, the file as a whole.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Place {
    /// The number of the dial in the pack, counted from 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dial: Option<usize>,
    /// Its id, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The number of the step, counted from 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum Problem {
    /// Not the format at all; `line` counts from 1.
    #[error("cannot be read at line {line}: {detail}")]
    Syntax { line: usize, detail: String },
    #[error("is missing")]
    Missing,
    #[error("is empty")]
    Empty,
    /// A field that a pack does not have; perhaps a misspelt one.
    #[error("is no field of a pack")]
    Unknown,
    /// `expected`: `text`, `number` (a whole one from 0), `switch` (true or false), `list` or `table`.
    #[error("must be a {expected}")]
    Kind { expected: &'static str },
    /// The form of address is neither `informal` nor `formal`.
    #[error("must be \"informal\" or \"formal\"")]
    Address,
    #[error("is no language code of two or three small letters")]
    Language,
    #[error("is in a language that `languages` does not name")]
    Unlisted,
    /// An id of a pack or a dial with other characters than the allowed ones.
    #[error("has characters that an id may not have")]
    Id,
    #[error("is there twice")]
    Twice,
    #[error("has {len} characters, at most {max} are allowed")]
    TooLong { len: usize, max: usize },
    #[error("is {value}, allowed are {min} to {max}")]
    Range { value: usize, min: usize, max: usize },
    #[error("has a line break")]
    Lines,
    /// A character that is not to be seen or turns the direction of the text around, as `U+202E`.
    #[error("has the invisible character {code}")]
    Hidden { code: String },
    /// So many blank lines or spaces that a reader may take the text for ended.
    #[error("has too many blank lines or spaces one after the other")]
    Gap,
    /// The text with the longest step of each dial.
    #[error("with the longest step of each dial has about {tokens} tokens, at most {max} are allowed")]
    Budget { tokens: usize, max: usize },
    /// A shipped pack whose id is not its directory.
    #[error("is not the name of its directory")]
    Directory,
    /// The id of a shipped pack.
    #[error("belongs to a shipped pack")]
    Taken,
    #[error("has {bytes} bytes, at most {max} are allowed")]
    TooBig { bytes: usize, max: usize },
    #[error("is one pack too many, at most {max} are allowed")]
    TooMany { max: usize },
}

impl Place {
    pub fn field(&self, field: &str) -> Self {
        Self { field: Some(quoted(field)), ..self.clone() }
    }

    pub fn lang(&self, code: &str) -> Self {
        Self { lang: Some(quoted(code)), ..self.clone() }
    }

    pub fn is(self, problem: Problem) -> Fault {
        Fault { at: self, problem }
    }
}

/// A name from the pack as a fault may repeat it: short, and nothing in it that is not to be seen.
pub(super) fn quoted(name: &str) -> String {
    name.chars().filter(|c| !c.is_control() && !letters::is_hidden(*c)).take(MAX_QUOTED).collect()
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Place { dial, id, step, field, lang } = &self.at;
        match (dial, id) {
            (_, Some(id)) => write!(f, "dial `{id}`")?,
            (Some(n), None) => write!(f, "dial {n}")?,
            (None, None) => {}
        }
        if let Some(step) = step {
            write!(f, ", step {step}")?;
        }
        if let Some(field) = field {
            let colon = if dial.is_some() { ": " } else { "" };
            let lang = lang.as_ref().map(|l| format!(".{l}")).unwrap_or_default();
            write!(f, "{colon}`{field}{lang}`")?;
        }
        if self.at == Place::default() {
            write!(f, "the file")?;
        }
        write!(f, " {}", self.problem)
    }
}

/// The faults one below the other, for a developer.
pub(super) fn list(faults: &[Fault]) -> String {
    faults.iter().map(Fault::to_string).collect::<Vec<_>>().join("\n")
}
