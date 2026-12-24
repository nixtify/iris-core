//! The characters the app can offer, as data for its menu (personas/README.md). The app knows no dial by name: what it
//! shows and what a choice may hold comes from here. So does a character the user imports: the app keeps its file and
//! hands it over; nothing else reaches the imported ones.

use iris_agent::persona::{self, imported, Address, Dial, Fault, Persona, Step};
use iris_agent::prompt;
use serde_json::{json, Map, Value};

/// Every persona pack in the language `lang` (a pack without it answers in English), the shipped ones and then the
/// imported ones ([`personas_load`]), as JSON:
/// `{"standard","addresses":{"informal","formal"},"personas":[{"id","name","address","imported","text","tokens_max",
/// "dials":[{"id","label","default","steps":[{"label","about","example","text","may_decline"}]}]}]}`.
///
/// `standard` is the pack that speaks without a choice, `addresses` the sentence the model gets for each form of address,
/// `address` the pack's own form. What the model reads about a character is `text`, the `text` of each chosen step that
/// is not empty, and the sentence of its form of address, in this order. `tokens_max` is the most tokens it takes for
/// that without the address, an estimate that holds for every position of the dials. `default` is the number of a step,
/// counted from 0. `label`, `about` and `example` (only where the step has one) are for the menu; the model never
/// reads them. `may_decline` (only where it is true): on this step the fixed rules let her turn down a joke or a game.
#[uniffi::export]
pub fn personas(lang: String) -> String {
    let lang = lang.as_str();
    json!({
        "standard": persona::standard().id(),
        "addresses": {"informal": prompt::address(lang, Address::Informal), "formal": prompt::address(lang, Address::Formal)},
        "personas": persona::all().iter().chain(&imported::all()).map(|p| pack(p, lang)).collect::<Vec<_>>(),
    })
    .to_string()
}

/// Checks the file of a character the user wants to import, for the preview; nothing is kept. JSON:
/// `{"id","languages":{"<code>":<a pack as in [`personas`]>}}`, so that the user can read what the model gets in every
/// language the character has, or `{"faults":[{"dial","id","step","field","lang","reason",…}]}`, everything that is wrong
/// (personas/README.md, "Importing"). `dial` and `step` are numbers counted from 0, `id` is the dial's; each is there only
/// where it says something, and `reason` brings its own values, such as `max`.
#[uniffi::export]
pub fn persona_check(source: String) -> String {
    match imported::check(&source) {
        Ok(p) => json!({"id": p.id(), "languages": p.languages().map(|code| (code.to_string(), pack(&p, code))).collect::<Map<_, _>>()}),
        Err(faults) => refused(&faults),
    }
    .to_string()
}

/// Takes the files the app keeps as the imported characters, in place of the ones before: at its start, before anything
/// else needs a character, and after each change. JSON, one entry per file in their order: `{"id"}`, or `{"faults"}` as in
/// [`persona_check`]. A file that is not right leaves the others alone.
#[uniffi::export]
pub fn personas_load(sources: Vec<String>) -> String {
    let results = imported::load(&sources).into_iter().map(|r| r.map_or_else(|faults| refused(&faults), |id| json!({"id": id})));
    Value::from_iter(results).to_string()
}

fn refused(faults: &[Fault]) -> Value {
    json!({"faults": faults})
}

fn pack(p: &Persona, lang: &str) -> Value {
    json!({
        "id": p.id(),
        "name": p.name(),
        "address": p.address(),
        "imported": p.imported(),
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
    if s.may_decline() {
        step["may_decline"] = json!(true);
    }
    step
}
