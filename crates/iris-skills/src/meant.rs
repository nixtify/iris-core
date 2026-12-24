//! What a language model can choose from when the name it sent fits nothing or several things.

use crate::data;
use serde_json::{json, Value};

/// How many the model is told of.
const OFFERED: usize = 10;

/// `{key: [what the model can choose from], more?}`.
pub(crate) fn offer<T>(key: &str, items: &[T], show: impl Fn(&T) -> Value) -> Value {
    let more = items.len().saturating_sub(OFFERED);
    let shown: Vec<Value> = items.iter().take(OFFERED).map(show).collect();
    data::with(json!({ key: shown }), json!({"more": (more > 0).then_some(more)}))
}
