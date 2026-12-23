//! The dials of a persona pack: sliders with named steps that the pack itself describes in its toml file
//! (personas/README.md, "Dials"). Nothing in the code knows a dial by name. The text of a chosen step goes into the
//! instruction ([`super::Character`]); `label`, `about` and `example` are for the menu of the app and never reach the model.

use super::Config;
use serde::Deserialize;
use std::collections::BTreeMap;

/// A text in every language of the pack.
pub(super) type Localized = BTreeMap<String, String>;

/// The bounds of the dials (`[dials]` in `personas/config.toml`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    /// Most dials of one pack.
    pub max: usize,
    pub min_steps: usize,
    pub max_steps: usize,
    /// Most characters of a `label` (of a dial or a step), of an `about` and of an `example`.
    pub max_label: usize,
    pub max_about: usize,
    pub max_example: usize,
}

/// A checked dial.
#[derive(Debug, Clone, PartialEq)]
pub struct Dial {
    id: String,
    default: usize,
    label: Localized,
    steps: Vec<Step>,
}

/// One position of a dial.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    label: Localized,
    about: Localized,
    example: Option<Localized>,
    text: Localized,
    may_decline: bool,
}

impl Dial {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The position the pack starts with, counted from 0.
    pub fn default_step(&self) -> usize {
        self.default
    }

    pub fn label(&self, lang: &str) -> &str {
        say(&self.label, lang)
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The step with the longest text in `lang`, for the budget.
    pub(super) fn longest(&self, lang: &str) -> usize {
        (0..self.steps.len()).max_by_key(|&n| self.steps[n].text(lang).len()).unwrap_or(self.default)
    }
}

impl Step {
    pub fn label(&self, lang: &str) -> &str {
        say(&self.label, lang)
    }

    /// What the step does, for the menu.
    pub fn about(&self, lang: &str) -> &str {
        say(&self.about, lang)
    }

    /// A sentence as she might say it on this step, for the menu only: a model that read it would repeat it.
    pub fn example(&self, lang: &str) -> Option<&str> {
        self.example.as_ref().map(|e| say(e, lang))
    }

    /// What the model reads; empty when the step adds nothing.
    pub fn text(&self, lang: &str) -> &str {
        say(&self.text, lang)
    }

    /// Whether the persona may turn down a mere amusement on this step. The sentence that allows and bounds it is
    /// `may_decline` in `lang/agent/<code>.toml`, never the pack's.
    pub fn may_decline(&self) -> bool {
        self.may_decline
    }
}

fn say<'a>(texts: &'a Localized, lang: &str) -> &'a str {
    texts.get(lang).unwrap_or_else(|| &texts[super::FALLBACK])
}

/// What is wrong at one place of a dial.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    #[error("is missing")]
    Missing,
    #[error("is empty")]
    Empty,
    #[error("is in a language that `languages` does not name")]
    Unlisted,
    #[error("may only have the letters a to z and _")]
    Id,
    #[error("is there twice")]
    Twice,
    #[error("has {len} characters, at most {max} are allowed")]
    TooLong { len: usize, max: usize },
    #[error("is {count}, allowed are {min} to {max}")]
    Count { count: usize, min: usize, max: usize },
    #[error("is {value}, but the last step is {last}")]
    NoStep { value: usize, last: usize },
}

/// A [`Problem`] and its place: the dial, the step and the field.
pub(super) type Fault = (String, Problem);

/// `[[dial]]` as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawDial {
    id: Option<String>,
    default: Option<usize>,
    label: Option<Localized>,
    #[serde(default)]
    step: Vec<RawStep>,
}

/// `[[dial.step]]` as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStep {
    label: Option<Localized>,
    about: Option<Localized>,
    example: Option<Localized>,
    text: Option<Localized>,
    #[serde(default)]
    may_decline: bool,
}

/// Checks the dials of a pack that speaks `languages`.
pub(super) fn check(raw: Vec<RawDial>, languages: &[String], config: &Config) -> Result<Vec<Dial>, Fault> {
    let bounds = &config.dials;
    if raw.len() > bounds.max {
        return Err(("the number of dials".into(), Problem::Count { count: raw.len(), min: 0, max: bounds.max }));
    }
    let mut dials: Vec<Dial> = Vec::new();
    for (n, dial) in raw.into_iter().enumerate() {
        let id = dial.id.ok_or_else(|| (format!("dial number {}: `id`", n + 1), Problem::Missing))?;
        let at = format!("dial `{id}`");
        let fault = |what: &str, problem| (format!("{at}: {what}"), problem);
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            return Err(fault("`id`", Problem::Id));
        }
        if dials.iter().any(|d| d.id == id) {
            return Err(fault("`id`", Problem::Twice));
        }
        let label = words(dial.label, languages, Some(bounds.max_label), &at, "label")?;
        let count = dial.step.len();
        if !(bounds.min_steps..=bounds.max_steps).contains(&count) {
            return Err(fault("the number of steps", Problem::Count { count, min: bounds.min_steps, max: bounds.max_steps }));
        }
        let default = dial.default.ok_or_else(|| fault("`default`", Problem::Missing))?;
        if default >= count {
            return Err(fault("`default`", Problem::NoStep { value: default, last: count - 1 }));
        }
        let mut steps = Vec::new();
        for (n, step) in dial.step.into_iter().enumerate() {
            let at = format!("{at}, step {n}");
            steps.push(Step {
                label: words(step.label, languages, Some(bounds.max_label), &at, "label")?,
                about: words(step.about, languages, Some(bounds.max_about), &at, "about")?,
                example: step.example.map(|e| words(Some(e), languages, Some(bounds.max_example), &at, "example")).transpose()?,
                text: words(step.text, languages, None, &at, "text")?,
                may_decline: step.may_decline,
            });
        }
        dials.push(Dial { id, default, label, steps });
    }
    Ok(dials)
}

/// The text `field` of `at` in each of `languages` and in no other, trimmed. With `max` it is shown in the menu: it must say something and
/// have at most so many characters. Without, it is for the model and may be empty; the pack's budget bounds it.
fn words(raw: Option<Localized>, languages: &[String], max: Option<usize>, at: &str, field: &str) -> Result<Localized, Fault> {
    let raw = raw.ok_or_else(|| (format!("{at}: `{field}`"), Problem::Missing))?;
    let place = |code: &str| format!("{at}: `{field}.{code}`");
    if let Some(code) = raw.keys().find(|code| !languages.contains(code)) {
        return Err((place(code), Problem::Unlisted));
    }
    let mut texts = Localized::new();
    for code in languages {
        let text = raw.get(code).ok_or_else(|| (place(code), Problem::Missing))?.trim();
        if let Some(max) = max {
            let len = text.chars().count();
            if len == 0 {
                return Err((place(code), Problem::Empty));
            }
            if len > max {
                return Err((place(code), Problem::TooLong { len, max }));
            }
        }
        texts.insert(code.clone(), text.to_string());
    }
    Ok(texts)
}
