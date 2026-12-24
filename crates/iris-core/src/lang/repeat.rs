//! The words of a language for how something repeats (`[time.repeat]` in its TOML).

use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct RepeatWords {
    pub daily: Vec<String>,
    pub weekdays: Vec<String>,
    pub weekly: Vec<String>,
    /// Words that leave days out ("außer"), words that do so only with a day behind them ("but"), and "nicht", which does so
    /// only at the end of a sentence.
    #[serde(default)]
    pub except: Vec<String>,
    #[serde(default)]
    pub but: Vec<String>,
    #[serde(default)]
    pub not: Vec<String>,
    /// What may stand behind the days as well, once `not` is in front of them: "not on Sundays anymore".
    #[serde(default)]
    pub not_end: Vec<String>,
    /// Around the days: small words in front ("am"), what a weekday ends in ("sonntags"), and words for Saturday and Sunday.
    #[serde(default)]
    pub day_fillers: Vec<String>,
    #[serde(default)]
    pub day_endings: Vec<String>,
    #[serde(default)]
    pub weekend: Vec<String>,
    /// The same said of all of them ("an Wochenenden"), and what a weekday ends in when all of them are meant ("montags").
    #[serde(default)]
    pub weekends: Vec<String>,
    #[serde(default)]
    pub all_endings: Vec<String>,
    /// Behind a day it is about: "Sonntag ausgenommen", "sonntags nicht mehr". In front of "sonntags nicht": "aber", "nur".
    #[serde(default)]
    pub except_behind: Vec<String>,
    #[serde(default)]
    pub except_lead: Vec<String>,
    /// "von" and "bis" of "von Montag bis Freitag".
    #[serde(default)]
    pub from: Vec<String>,
    #[serde(default)]
    pub through: Vec<String>,
    /// "immer am Montag".
    #[serde(default)]
    pub always: Vec<String>,
    /// Parts of the day behind "jeden" or at the end of a weekday ("Montagabend"), as morning, afternoon, evening or night.
    /// Any other value is a part that is known but not understood.
    #[serde(default)]
    pub parts: HashMap<String, String>,
    /// Where a repetition ends ("bis"), where it starts ("ab"), and what else limits it to a month ("im").
    #[serde(default)]
    pub until: Vec<String>,
    #[serde(default)]
    pub starting: Vec<String>,
    #[serde(default)]
    pub within: Vec<String>,
    /// What a reminder is about begins behind these; behind `clause` a time that came before it is complete ("dass sonntags zu ist").
    #[serde(default)]
    pub about: Vec<String>,
    #[serde(default)]
    pub clause: Vec<String>,
    /// Every other rhythm, as one regular expression ("jeden zweiten Montag", "alle zwei Wochen"): not understood, but noticed.
    #[serde(default)]
    pub other: Option<String>,
    #[serde(skip)]
    pub other_rx: Option<regex::Regex>,
}
