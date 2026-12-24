//! The dials of a persona pack: sliders with named steps that the pack itself describes in its toml file
//! (personas/README.md, "Dials"). Nothing in the code knows a dial by name. The text of a chosen step goes into the
//! instruction ([`super::Character`]); `label`, `about` and `example` are for the menu of the app and never reach the model.

use super::fault::{quoted, Fault, Place, Problem};
use super::fields::Fields;
use super::{letters, Config};
use serde::Deserialize;
use std::collections::BTreeMap;
use toml::{Table, Value};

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

    /// The longest text of a step in `lang`, for the budget.
    pub(super) fn longest(&self, lang: &str) -> &str {
        self.steps.iter().map(|s| s.text(lang)).max_by_key(|t| t.len()).unwrap_or_default()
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

/// Checks the dials of a pack that speaks `languages`. Those that are right are returned, whatever is wrong with the others.
pub(super) fn check(raw: Vec<Table>, languages: &[String], config: &Config, faults: &mut Vec<Fault>) -> Vec<Dial> {
    let max = config.dials.max;
    if raw.len() > max {
        faults.push(Place::default().field("dial").is(Problem::Range { value: raw.len(), min: 0, max }));
    }
    let mut ids: Vec<String> = Vec::new();
    let mut dials = Vec::new();
    for (n, table) in raw.into_iter().enumerate() {
        let mut fields = Fields::new(table, Place { dial: Some(n), ..Place::default() });
        let id = fields.required::<String>("id");
        if let Some(id) = &id {
            fields.at.id = Some(quoted(id)).filter(|id| !id.is_empty());
            if let Some(problem) = id_problem(id, |c| c.is_ascii_lowercase() || c == '_', config) {
                fields.fault("id", problem);
            } else if ids.contains(id) {
                fields.fault("id", Problem::Twice);
            }
            ids.push(id.clone());
        }
        let dial = read(&mut fields, languages, &config.dials);
        let wrong = fields.end();
        if let (Some(id), Some((label, default, steps)), true) = (id, dial, wrong.is_empty()) {
            dials.push(Dial { id, default, label, steps });
        }
        faults.extend(wrong);
    }
    dials
}

/// What is wrong with an id of the characters `allowed`, of a dial or of a pack.
pub(super) fn id_problem(id: &str, allowed: impl Fn(char) -> bool, config: &Config) -> Option<Problem> {
    let len = id.chars().count();
    match () {
        _ if id.is_empty() => Some(Problem::Empty),
        _ if !id.chars().all(allowed) => Some(Problem::Id),
        _ if len > config.max_id => Some(Problem::TooLong { len, max: config.max_id }),
        _ => None,
    }
}

/// The label, the default and the steps of a dial. `None` always comes with a fault.
fn read(fields: &mut Fields, languages: &[String], bounds: &Bounds) -> Option<(Localized, usize, Vec<Step>)> {
    let label = words(fields, "label", languages, Some(bounds.max_label), true);
    let default = fields.required::<usize>("default");
    let raw: Vec<Table> = fields.required("step")?;
    let count = raw.len();
    if !(bounds.min_steps..=bounds.max_steps).contains(&count) {
        fields.fault("step", Problem::Range { value: count, min: bounds.min_steps, max: bounds.max_steps });
    }
    if let Some(value) = default.filter(|d| *d >= count && count > 0) {
        fields.fault("default", Problem::Range { value, min: 0, max: count - 1 });
    }
    let mut steps = Vec::new();
    for (n, table) in raw.into_iter().enumerate() {
        let mut step = Fields::new(table, Place { step: Some(n), ..fields.at.clone() });
        let label = words(&mut step, "label", languages, Some(bounds.max_label), true);
        let about = words(&mut step, "about", languages, Some(bounds.max_about), true);
        let example = words(&mut step, "example", languages, Some(bounds.max_example), false);
        let text = words(&mut step, "text", languages, None, true);
        let may_decline = step.optional("may_decline").unwrap_or(false);
        fields.faults.extend(step.end());
        if let (Some(label), Some(about), Some(text)) = (label, about, text) {
            steps.push(Step { label, about, example, text, may_decline });
        }
    }
    Some((label?, default?, steps))
}

/// The text `field` in each of `languages` and in no other, trimmed. With `max` it is shown in the menu: it must say something,
/// on one line, and have at most so many characters. Without, it is for the model and may be empty; the pack's budget
/// bounds it. `None`: it is not there or not right in every language.
fn words(fields: &mut Fields, field: &str, languages: &[String], max: Option<usize>, required: bool) -> Option<Localized> {
    let raw: Table = if required { fields.required(field)? } else { fields.optional(field)? };
    let (texts, faults) = localized(raw, languages, &fields.at.field(field), |text| max.and_then(|max| shown_problem(text, max)));
    let right = faults.is_empty();
    fields.faults.extend(faults);
    right.then_some(texts)
}

/// What is wrong with a `text` of the menu.
pub(super) fn shown_problem(text: &str, max: usize) -> Option<Problem> {
    let len = text.chars().count();
    match () {
        _ if text.is_empty() => Some(Problem::Empty),
        _ if text.contains(['\n', '\t']) => Some(Problem::Lines),
        _ if len > max => Some(Problem::TooLong { len, max }),
        _ => None,
    }
}

/// The texts of `raw` at the place `at`, trimmed: one in each of `languages`, none in another, each without hidden characters
/// and without what `problem` finds.
pub(super) fn localized(mut raw: Table, languages: &[String], at: &Place, problem: impl Fn(&str) -> Option<Problem>) -> (Localized, Vec<Fault>) {
    let (mut texts, mut faults) = (Localized::new(), Vec::new());
    for code in languages {
        let text = match raw.remove(code) {
            None => Err(Problem::Missing),
            Some(Value::String(text)) => {
                let text = text.trim();
                letters::first_hidden(text).map(|code| Problem::Hidden { code }).or_else(|| problem(text)).map_or(Ok(text.to_string()), Err)
            }
            Some(_) => Err(Problem::Kind { expected: "text" }),
        };
        match text {
            Ok(text) => drop(texts.insert(code.clone(), text)),
            Err(problem) => faults.push(at.lang(code).is(problem)),
        }
    }
    faults.extend(raw.keys().map(|code| at.lang(code).is(Problem::Unlisted)));
    (texts, faults)
}
