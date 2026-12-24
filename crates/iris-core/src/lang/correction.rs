//! How the language corrects what was just said.

use super::Pattern;
use serde::Deserialize;

/// Regular expressions over the normalised sentence (`Utterance::norm`), or over one of its words.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectionWords {
    /// Says that something before it was wrong ("nein", "ich meine"). When the correction is not understood, nothing is done.
    pub marker: Pattern,
    /// May say so ("lieber", "actually"), and does only with a time behind it.
    pub soft: Pattern,
    /// The word in front of a marker that makes it a part of what is said ("daran, Nein zu sagen").
    pub said: Pattern,
    /// The word behind a marker, without a comma between them, that does the same ("no longer").
    #[serde(default)]
    pub goes_on: Option<Pattern>,
    /// One word of a correction that says nothing itself ("stell ihn auf 8").
    pub fill: Pattern,
    /// What is left of a request without its time when it says nothing else ("weck mich").
    pub bare: Pattern,
}
