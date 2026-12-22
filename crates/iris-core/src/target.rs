//! What an action that waits for the user's yes is about: looked up before the question, so that the question names the
//! real thing and not the model's word for it, and held to after the yes.

use serde_json::{Map, Value};

/// The things one action is carried out on, as [`crate::Skill::resolve`] found them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Target {
    /// Their full keys (an entry's id, a notification's key). Neither the model nor the app gets to see them.
    pub keys: Vec<String>,
    /// What they are really called: these values take the place of the model's own in the action's arguments.
    pub args: Map<String, Value>,
    /// What else the question tells of them (the app, the time, how many).
    pub facts: Map<String, Value>,
}

impl Target {
    /// `args` and `facts` are objects.
    pub fn new(keys: Vec<String>, args: Value, facts: Value) -> Self {
        let fields = |value| if let Value::Object(fields) = value { fields } else { Map::new() };
        Self { keys, args: fields(args), facts: fields(facts) }
    }
}
