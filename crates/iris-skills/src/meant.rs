//! Which note or list entry a tool call means, for the calls that delete: exactly one, or what the model can choose
//! from. A note has no short `id` as a reminder does: two with the same text are the same to the user, so either will do.

use crate::data;
use iris_core::Entry;
use serde_json::{json, Value};

/// How many the model is told of.
const OFFERED: usize = 10;
/// How much of a text it is told, in characters. As a `title` it takes no more than 200.
const SHOWN: usize = 199;

/// The one of `items` that `title` names ([`crate::by_title`]). Of several that read the same it is the first; of several
/// that differ only in capitals the one written like `title`. Otherwise all that fit, and none is `[]`.
pub(crate) fn one(items: &[Entry], title: &str) -> Result<Entry, Vec<Entry>> {
    let mut fitting = match crate::by_title(items, title) {
        Ok(entry) => return Ok(entry.clone()),
        Err(crate::Miss::None) => return Err(Vec::new()),
        Err(crate::Miss::Several(fitting)) => fitting,
    };
    let mut seen = std::collections::HashSet::new();
    fitting.retain(|e| seen.insert((e.title.clone(), e.collection.clone())));
    let mut same = fitting.iter().filter(|e| e.title == title);
    match (fitting.as_slice(), same.next(), same.next()) {
        ([entry], ..) | (_, Some(entry), None) => Ok(entry.clone()),
        _ => Err(fitting),
    }
}

/// An entry as it was when the user was asked about all of them: what says something else at the yes is not what they said
/// yes to.
pub(crate) fn as_asked(entry: &Entry) -> String {
    format!("{}\n{}", entry.id, entry.title)
}

/// `{key: [what the model can choose from], more?}`.
pub(crate) fn offer<T>(key: &str, items: &[T], show: impl Fn(&T) -> Value) -> Value {
    let more = items.len().saturating_sub(OFFERED);
    let shown: Vec<Value> = items.iter().take(OFFERED).map(show).collect();
    data::with(json!({ key: shown }), json!({"more": (more > 0).then_some(more)}))
}

/// The beginning of a long text. It names its entry just as the whole text does.
pub(crate) fn beginning(text: &str) -> String {
    match text.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}
