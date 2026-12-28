//! The argument kind [`Kind::Objects`]: a list of entries, each an object of declared fields, so that one call can
//! carry many structured items at once (fifteen rolls, six eggs, each with a quantity, a unit and a note).
//!
//! A field has one of the other kinds and is checked by the same rules as an argument of that kind
//! ([`check_fields`]). There is one level only: a field is never itself `Objects`, which the module loader
//! refuses ([`ArgSpec::problem`]). Nothing of a list is dropped silently: one entry that does not fit rejects the call.

use super::values::check_fields;
use super::{Action, ArgSpec, Args, Kind, Reject, Rejection, DEFAULT_COUNT};
use jiff::Zoned;
use serde_json::Value;

/// The quotes of a JSON string and one character of two bytes: less could hold no text.
const MIN_MARKDOWN_BYTES: usize = 4;

/// Checks an `Objects` value: an array of one to `count` objects, each checked field by field.
pub(super) fn check(spec: &ArgSpec, raw: &Value, now: &Zoned) -> Result<Value, Rejection> {
    let list = raw.as_array().ok_or(Reject::Malformed)?;
    if list.is_empty() || list.len() > spec.count.unwrap_or(DEFAULT_COUNT) {
        return Err(Reject::Count.into());
    }
    let entries = list
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let object = entry.as_object().ok_or_else(|| Rejection::from(Reject::Malformed).in_entry(i))?;
            check_fields(&spec.fields, object, &[], now).map(Value::Object).map_err(|r| r.in_entry(i))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Array(entries))
}

impl ArgSpec {
    /// What is wrong with this argument as declared in `module.toml`, `None` when nothing is. The loader refuses a
    /// module with such an argument, so the registry only ever holds arguments that pass.
    pub fn problem(&self) -> Option<String> {
        let name = &self.name;
        if self.count == Some(0) {
            return Some(format!("argument {name}: count must be at least 1"));
        }
        if self.kind == Kind::Markdown {
            if self.max.is_some() {
                return Some(format!("argument {name}: markdown is limited by max_bytes, not by max"));
            }
            if self.max_bytes.is_some_and(|m| m < MIN_MARKDOWN_BYTES) {
                return Some(format!("argument {name}: max_bytes must be at least {MIN_MARKDOWN_BYTES}"));
            }
        } else if self.max_bytes.is_some() {
            return Some(format!("argument {name}: only a markdown argument has max_bytes"));
        }
        if self.nonempty && self.kind != Kind::Markdown {
            return Some(format!("argument {name}: only a markdown argument can be nonempty, every other text is refused when it is empty"));
        }
        if self.kind != Kind::Objects {
            return (!self.fields.is_empty()).then(|| format!("argument {name}: only an objects argument has fields"));
        }
        if self.fields.is_empty() {
            return Some(format!("argument {name}: an objects argument needs fields"));
        }
        for (i, field) in self.fields.iter().enumerate() {
            if field.kind == Kind::Objects {
                return Some(format!("argument {name}: field {} is objects, but an entry cannot hold another list of objects (one level only)", field.name));
            }
            if self.fields[..i].iter().any(|f| f.name == field.name) {
                return Some(format!("argument {name}: field {} is declared twice", field.name));
            }
            if let Some(p) = field.problem() {
                return Some(format!("argument {name}: {p}"));
            }
        }
        unless_problem(&self.fields).map(|p| format!("argument {name}: {p}"))
    }
}

/// What is wrong with an `unless` among `specs`, the arguments of one action or the fields of one entry. The argument it
/// names must be there and optional: were it required, the other one would never be looked at.
pub(crate) fn unless_problem(specs: &[ArgSpec]) -> Option<String> {
    specs.iter().find_map(|spec| {
        let other = spec.unless.as_ref()?;
        match specs.iter().find(|s| s.name == *other && s.name != spec.name) {
            None => Some(format!("argument {}: unless names {other}, which is no other argument", spec.name)),
            Some(o) if o.required => Some(format!("argument {}: unless names {other}, which is required itself", spec.name)),
            Some(_) => None,
        }
    })
}

/// Whether `key` of a module's `[args]` words names something the model is told about: an argument
/// (`<action id>.<argument>`) or a field of an objects argument (`<action id>.<argument>.<field>`).
pub fn is_described_argument(actions: &[Action], key: &str) -> bool {
    actions.iter().any(|a| {
        let Some(rest) = key.strip_prefix(a.id.as_str()).and_then(|r| r.strip_prefix('.')) else { return false };
        let (arg, field) = match rest.split_once('.') {
            Some((arg, field)) => (arg, Some(field)),
            None => (rest, None),
        };
        a.args.iter().any(|spec| spec.name == arg && field.is_none_or(|f| spec.fields.iter().any(|x| x.name == f)))
    })
}

impl<'a> Args<'a> {
    /// The entries of an [`Kind::Objects`] argument, each read like the arguments themselves (`text`, `number`, …);
    /// empty when the argument was not given. A field left out or sent as `null` is absent from its entry.
    pub fn objects(&self, name: &str) -> Vec<Args<'a>> {
        self.0.get(name).and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_object).map(Args).collect()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
