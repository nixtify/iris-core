//! What the functions of the workspace answer: `ok` and the result, or the code of what went wrong.

use iris_store::refusal::{Error, Refusal};
use iris_store::text::NameFault;
use iris_store::workspace;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

/// A JSON object without `ok`: the result, or `error` with what belongs to it.
pub(super) type Answer = Result<Value, Value>;

pub(super) fn answered(answer: Answer) -> String {
    let (mut object, ok) = match answer {
        Ok(result) => (result, true),
        Err(problem) => (problem, false),
    };
    object["ok"] = json!(ok);
    object.to_string()
}

pub(super) fn request<T: DeserializeOwned>(json: &str) -> Result<T, Value> {
    serde_json::from_str(json).map_err(|_| json!({"error": "protocol"}))
}

pub(super) fn refused(error: Error) -> Value {
    let refusal = match error {
        Error::Refused(refusal) => refusal,
        Error::Store(error) => return failed(error),
    };
    let mut problem = json!({"error": refusal.code(), "field": refusal.field()});
    match refusal {
        Refusal::NotEmpty { content, .. } => {
            problem["content"] = content.into_iter().map(|(table, rows)| (table.name().to_string(), json!(rows))).collect::<serde_json::Map<_, _>>().into();
        }
        Refusal::NameTaken { name, .. } => problem["name"] = json!(name),
        Refusal::Invalid { fault: Some(fault), .. } => problem["fault"] = json!(code_of(fault)),
        _ => {}
    }
    problem
}

/// For a failure that no other request would change.
pub(super) fn failed(error: workspace::Error) -> Value {
    let refused = iris_store::steps::refused(error);
    let mut problem = json!({"error": refused.code});
    if let (Some(problem), Value::Object(data)) = (problem.as_object_mut(), refused.data) {
        problem.extend(data);
    }
    problem
}

fn code_of(fault: NameFault) -> &'static str {
    match fault {
        NameFault::Empty => "empty",
        NameFault::TooLong { .. } => "too_long",
        NameFault::ControlCharacter => "control_character",
        NameFault::ReversesText => "reverses_text",
    }
}
