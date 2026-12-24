//! The character the user chose in the app, as it comes with a request. An update can take away a pack, a dial or a step
//! the user had chosen. That never costs an answer: the default takes its place, and the app is told.

use super::{get, imported, standard, Address, Character, NoSuchChoice};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// What of a choice the packs do not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// The pack: the standard one speaks, with its own defaults.
    Persona,
    /// The form of address: the pack's own holds.
    Address,
    /// A dial.
    Dial,
    /// A step of a dial that exists: the dial stands on its default.
    Step,
}

/// One part of a choice that fell back on its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fallback {
    pub what: Part,
    /// The pack or the dial, when the choice names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl Character {
    /// The character of `{"id", "address", "dials": {"<id>": <step>}}`. Every field may be missing: the standard pack, its
    /// form of address, the default of the dial. So may the whole choice (`null`).
    pub fn chosen(choice: &Value) -> (Self, Vec<Fallback>) {
        let mut lost = Vec::new();
        let mut fell = |what, id: Option<&str>| lost.push(Fallback { what, id: id.map(str::to_string) });
        let id = &choice["id"];
        let named = |id: &str| get(id).cloned().or_else(|| imported::get(id));
        let pack = if id.is_null() { Some(standard().clone()) } else { id.as_str().and_then(named) };
        let Some(pack) = pack.filter(|_| choice.is_null() || choice.is_object()) else {
            // the rest of the choice was made for another character
            fell(Part::Persona, id.as_str());
            return (Self::new(standard()), lost);
        };
        let mut character = Self::new(&pack);
        match &choice["address"] {
            Value::Null => {}
            address => match Address::deserialize(address) {
                Ok(address) => character = character.addressing(address),
                Err(_) => fell(Part::Address, None),
            },
        }
        match &choice["dials"] {
            Value::Null => {}
            Value::Object(dials) => {
                // by name, whatever order the app sent them in
                for (id, step) in dials.iter().collect::<BTreeMap<_, _>>() {
                    // a number that is no step of any dial is one the dial does not have
                    let step = step.as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(usize::MAX);
                    match character.clone().with(id, step) {
                        Ok(turned) => character = turned,
                        Err(NoSuchChoice::Dial { .. }) => fell(Part::Dial, Some(id)),
                        Err(NoSuchChoice::Step { .. }) => fell(Part::Step, Some(id)),
                    }
                }
            }
            _ => fell(Part::Dial, None),
        }
        (character, lost)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lost(choice: Value) -> Value {
        let (character, lost) = Character::chosen(&choice);
        // what is left of the choice always speaks
        assert!(!character.text("en").is_empty());
        json!(lost)
    }

    #[test]
    fn what_a_choice_leaves_out_stands_on_its_default() {
        for choice in [json!(null), json!({}), json!({"id": standard().id()}), json!({"dials": {}})] {
            assert_eq!(Character::chosen(&choice), (Character::new(standard()), Vec::new()), "{choice}");
        }
    }

    #[test]
    fn a_choice_sets_the_pack_the_address_and_the_dials() {
        let (iris, fell) = Character::chosen(&json!({"address": "formal", "dials": {"humor": 0}}));
        assert_eq!((iris, fell), (Character::new(get("iris").unwrap()).with("humor", 0).unwrap().addressing(Address::Formal), Vec::new()));
        let (tilvar, fell) = Character::chosen(&json!({"id": "tilvar", "dials": {"formality": 2}}));
        assert_eq!((tilvar.persona().id(), tilvar.address(), fell), ("tilvar", Address::Formal, Vec::new()));
    }

    #[test]
    fn what_the_packs_do_not_have_falls_back_alone_and_is_named() {
        let (character, fell) = Character::chosen(&json!({"address": "royal", "dials": {"humor": 9, "mood": 1, "verbosity": 0}}));
        assert_eq!(character, Character::new(standard()).with("verbosity", 0).unwrap());
        assert_eq!(json!(fell), json!([{"what": "address"}, {"what": "step", "id": "humor"}, {"what": "dial", "id": "mood"}]));
    }

    #[test]
    fn a_pack_that_is_gone_takes_its_address_and_dials_with_it() {
        let (character, fell) = Character::chosen(&json!({"id": "nobody", "address": "formal", "dials": {"humor": 0}}));
        assert_eq!(character, Character::new(standard()));
        assert_eq!(json!(fell), json!([{"what": "persona", "id": "nobody"}]));
    }

    #[test]
    fn a_choice_that_makes_no_sense_never_stops_a_turn() {
        for choice in [json!("iris"), json!([1]), json!(3), json!({"id": 7}), json!({"id": {}})] {
            assert_eq!(lost(choice.clone())[0]["what"], "persona", "{choice}");
        }
        assert_eq!(lost(json!({"address": 1})), json!([{"what": "address"}]));
        assert_eq!(lost(json!({"dials": [2]})), json!([{"what": "dial"}]));
        for step in [json!(-1), json!(1.5), json!("2"), json!(null), json!(u64::MAX)] {
            assert_eq!(lost(json!({"dials": {"humor": step}})), json!([{"what": "step", "id": "humor"}]), "{step}");
        }
    }
}
