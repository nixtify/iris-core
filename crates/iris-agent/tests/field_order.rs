//! The model reads the fields of a result and the arguments of a tool in the order they were written. serde_json keeps
//! it only with `preserve_order`, and otherwise sorts by name. Run for this crate alone in CI, because in a build of the
//! workspace another dependency switches the feature on as well.

use iris_core::{actions::registry, tool::tool};
use serde_json::Value;

#[test]
fn a_result_keeps_the_order_of_its_fields() {
    let written = r#"{"ok":true,"title":"Müll","at":"2026-11-19T16:00","list":{"z":1,"a":2}}"#;
    assert_eq!(serde_json::from_str::<Value>(written).unwrap().to_string(), written);
}

#[test]
fn a_tool_names_its_arguments_in_the_order_of_the_module() {
    let action = registry().get("reminder.create").unwrap();
    let schema = tool(action, "en").unwrap().parameters;
    let named: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
    let args: Vec<&String> = action.args.iter().map(|a| &a.name).collect();
    assert_eq!(named, args);
    assert!(!args.is_sorted(), "the order of this action's arguments proves nothing");
}
