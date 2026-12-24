//! The one check of a persona pack, for a shipped one and for an imported one alike. A pack is one table: the fields of
//! `persona.toml` and `text`, what the model reads in each language. For a shipped pack that is in files of its own.

use super::fault::{Fault, Place, Problem};
use super::fields::Fields;
use super::{character, dial, letters, Address, Config, Dial, Disposition, Persona, FALLBACK, MAX_DISPOSITION_SENTENCES, MAX_DISPOSITION_STEPS};
use crate::tokens;
use std::collections::BTreeMap;
use toml::Table;

/// `source` as a table. What stops here is no pack yet, so it is the only fault.
pub(super) fn table(source: &str) -> Result<Table, Vec<Fault>> {
    toml::from_str(source).map_err(|e: toml::de::Error| {
        let before = e.span().map_or(0, |at| at.start.min(source.len()));
        let line = source.as_bytes()[..before].iter().filter(|b| **b == b'\n').count() + 1;
        // its first line says it, the rest shows where
        let detail = quoted_line(e.message());
        vec![Place::default().is(Problem::Syntax { line, detail })]
    })
}

fn quoted_line(message: &str) -> String {
    message.lines().next().unwrap_or_default().chars().filter(|c| !letters::is_hidden(*c)).take(160).collect()
}

/// Reads and checks a pack. `id_problem` says what else is wrong with its id. Every mistake is named, not only the first.
pub(super) fn pack(table: Table, config: &Config, id_problem: impl Fn(&str) -> Option<Problem>) -> Result<Persona, Vec<Fault>> {
    let mut fields = Fields::new(table, Place::default());
    let id = fields.required::<String>("id");
    if let Some(problem) = id.as_ref().and_then(|id| {
        dial::id_problem(id, |c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-', config).or_else(|| id_problem(id))
    }) {
        fields.fault("id", problem);
    }
    let name = fields.required("name").and_then(|v| shown(&mut fields, "name", v, config.max_name));
    let address = fields.required::<String>("address").and_then(|v| address(&mut fields, &v));
    let voice = fields.optional("voice").and_then(|v| shown(&mut fields, "voice", v, config.max_id));
    let avatar = fields.optional("avatar").and_then(|v| shown(&mut fields, "avatar", v, config.max_id));
    let disposition = fields.optional("disposition").map(|t| disposition(&mut fields, t)).unwrap_or_default();
    let named = fields.required::<Vec<String>>("languages");
    let raw = fields.required::<Table>("text").unwrap_or_default();
    // without a list, the languages of the texts are the ones to check the rest in
    let languages = match named {
        Some(named) => languages(&mut fields, named),
        None => raw.keys().cloned().collect(),
    };
    let (texts, faults) = dial::localized(raw, &languages, &Place::default().field("text"), |t| t.is_empty().then_some(Problem::Empty));
    fields.faults.extend(faults);
    let dials = fields.optional("dial").unwrap_or_default();
    let mut faults = fields.end();
    let dials = dial::check(dials, &languages, config, &mut faults);
    let tokens_max: BTreeMap<String, usize> = texts.iter().map(|(code, text)| (code.clone(), most_tokens(text, &dials, code))).collect();
    let max = config.max_tokens;
    faults.extend(tokens_max.iter().filter(|(_, n)| **n > max).map(|(code, n)| Place::default().field("text").lang(code).is(Problem::Budget { tokens: *n, max })));
    match (id, name, address) {
        (Some(id), Some(name), Some(address)) if faults.is_empty() => Ok(Persona { id, name, address, dials, disposition, voice, avatar, texts, tokens_max, imported: false }),
        _ => Err(faults),
    }
}

/// The most tokens the character takes in the language `code`: every position of the dials must fit, so the longest step
/// of each counts. The dials all speak it, or they would not have passed.
fn most_tokens(text: &str, dials: &[Dial], code: &str) -> usize {
    tokens::estimate(&character::lines(text, dials.iter().map(|d| d.longest(code))))
}

/// A short text that is shown, trimmed.
fn shown(fields: &mut Fields, field: &str, value: String, max: usize) -> Option<String> {
    let value = value.trim();
    match letters::first_hidden(value).map(|code| Problem::Hidden { code }).or_else(|| dial::shown_problem(value, max)) {
        Some(problem) => {
            fields.fault(field, problem);
            None
        }
        None => Some(value.to_string()),
    }
}

fn address(fields: &mut Fields, value: &str) -> Option<Address> {
    let known = [Address::Informal, Address::Formal].into_iter().find(|a| a.code() == value);
    if known.is_none() {
        fields.fault("address", Problem::Address);
    }
    known
}

fn disposition(fields: &mut Fields, table: Table) -> Disposition {
    let mut inner = Fields::new(table, Place::default());
    let mut bounded = |field: &str, max: u8, default: u8| {
        let value = inner.optional::<usize>(field).unwrap_or(default.into());
        u8::try_from(value).ok().filter(|v| *v <= max).unwrap_or_else(|| {
            inner.fault(field, Problem::Range { value, min: 0, max: max.into() });
            default
        })
    };
    let own = Disposition::default();
    let read = Disposition { steps: bounded("steps", MAX_DISPOSITION_STEPS, own.steps), sentences: bounded("sentences", MAX_DISPOSITION_SENTENCES, own.sentences) };
    let within = |f: Fault| Place::default().field(&format!("disposition.{}", f.at.field.unwrap_or_default())).is(f.problem);
    fields.faults.extend(inner.end().into_iter().map(within));
    read
}

/// The languages of a pack, each once.
fn languages(fields: &mut Fields, named: Vec<String>) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for code in named {
        let at = Place::default().field("languages").lang(&code);
        if !(2..=3).contains(&code.len()) || !code.chars().all(|c| c.is_ascii_lowercase()) {
            fields.faults.push(at.is(Problem::Language));
        } else if all.contains(&code) {
            fields.faults.push(at.is(Problem::Twice));
        } else {
            all.push(code);
        }
    }
    if !all.iter().any(|l| l == FALLBACK) {
        fields.faults.push(Place::default().field("languages").lang(FALLBACK).is(Problem::Missing));
    }
    all
}
