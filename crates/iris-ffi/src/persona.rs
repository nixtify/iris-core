//! The characters the app can offer, as data for its menu (personas/README.md). The app knows no dial by name: what it
//! shows and what a choice may hold comes from here.

use iris_agent::persona::{self, Address, Dial, Persona, Step};
use iris_agent::prompt;
use serde_json::{json, Value};

/// Every persona pack in the language `lang` (a pack without it answers in English), as JSON:
/// `{"standard","addresses":{"informal","formal"},"personas":[{"id","name","address","text","tokens_max","dials":[{"id",
/// "label","default","steps":[{"label","about","example","text"}]}]}]}`.
///
/// `standard` is the pack that speaks without a choice, `addresses` the sentence the model gets for each form of address,
/// `address` the pack's own form. What the model reads about a character is `text`, the `text` of each chosen step that
/// is not empty, and the sentence of its form of address, in this order. `tokens_max` is the most tokens it takes for
/// that without the address, an estimate that holds for every position of the dials. `default` is the number of a step,
/// counted from 0. `label`, `about` and `example` (only where the step has one) are for the menu; the model never
/// reads them.
#[uniffi::export]
pub fn personas(lang: String) -> String {
    let lang = lang.as_str();
    json!({
        "standard": persona::standard().id(),
        "addresses": {"informal": prompt::address(lang, Address::Informal), "formal": prompt::address(lang, Address::Formal)},
        "personas": persona::all().iter().map(|p| pack(p, lang)).collect::<Vec<_>>(),
    })
    .to_string()
}

fn pack(p: &Persona, lang: &str) -> Value {
    json!({
        "id": p.id(),
        "name": p.name(),
        "address": p.address(),
        "text": p.text(lang),
        "tokens_max": p.tokens_max(lang),
        "dials": p.dials().iter().map(|d| dial(d, lang)).collect::<Vec<_>>(),
    })
}

fn dial(d: &Dial, lang: &str) -> Value {
    json!({
        "id": d.id(),
        "label": d.label(lang),
        "default": d.default_step(),
        "steps": d.steps().iter().map(|s| step(s, lang)).collect::<Vec<_>>(),
    })
}

fn step(s: &Step, lang: &str) -> Value {
    let mut step = json!({"label": s.label(lang), "about": s.about(lang), "text": s.text(lang)});
    if let Some(example) = s.example(lang) {
        step["example"] = json!(example);
    }
    step
}
