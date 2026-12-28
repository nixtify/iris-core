//! Which tools a request offers the model: the base modules (`base = true` in module.toml), the modules the local
//! network finds likely, and `load_module` for the rest. Every tool sent costs input tokens and time on every round,
//! so the model sees what the request is probably about and can load anything else in one step.

use iris_core::actions::Action;
use iris_core::labels;
use iris_core::modules;
use iris_core::tool::{self, Risk, Tool};
use iris_core::Prediction;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Most modules taken from the network's ranking.
pub const TOP_K: usize = 3;
/// A label the network gives less than this is no hint at all.
pub const MIN_P: f32 = 0.05;
/// The function name of the tool that loads more modules.
pub const LOAD: &str = "load_module";

const DE: &str = include_str!("../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../lang/agent/en.toml");

#[derive(Deserialize)]
struct Words {
    load_module: String,
    load_module_arg: String,
}

fn words(lang: &str) -> &'static Words {
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| HashMap::from([("de", toml::from_str(DE).expect("lang/agent/de.toml is valid")), ("en", toml::from_str(EN).expect("lang/agent/en.toml is valid"))]));
    all.get(lang).unwrap_or_else(|| &all["en"])
}

/// The modules the network's rankings point at, most likely first: the request's own ranking, then the previous
/// request's best guess (a follow-up such as "und Milch" continues it). At most [`TOP_K`] from the request.
pub fn likely(ranking: &[Prediction], previous: &[Prediction]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |p: &Prediction| {
        if p.p.is_finite() && p.p >= MIN_P {
            if let Some(m) = labels::module(&p.label) {
                if !out.iter().any(|o| o == m) {
                    out.push(m.to_string());
                }
            }
        }
    };
    ranking.iter().take(TOP_K).for_each(&mut add);
    previous.iter().take(1).for_each(&mut add);
    out
}

fn is_base(module: &str) -> bool {
    modules::get(module).is_some_and(|m| m.base)
}

/// The actions offered at the start: those of base modules and of `likely` modules, in the registry's order.
pub fn offered<'a>(actions: &[&'a Action], likely: &[String]) -> Vec<&'a Action> {
    actions.iter().copied().filter(|a| is_base(a.family()) || likely.iter().any(|m| m == a.family())).collect()
}

/// The modules with available actions that are not offered yet, in the registry's order, each with its function names.
pub fn loadable(actions: &[&Action], offered: &[Tool]) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for a in actions.iter().filter(|a| !offered.iter().any(|t| t.id == a.id)) {
        let name = tool::name_of(&a.id);
        match out.iter_mut().find(|(m, _)| m == a.family()) {
            Some((_, names)) => names.push(name),
            None => out.push((a.family().to_string(), vec![name])),
        }
    }
    out
}

/// The `load_module` tool for the modules in `loadable`; `None` when nothing is left to load.
pub fn load_tool(loadable: &[(String, Vec<String>)], lang: &str) -> Option<Tool> {
    if loadable.is_empty() {
        return None;
    }
    let w = words(lang);
    // "alarm (set, next)": the function names without their module prefix, which the model puts back together
    let verbs = |m: &str, names: &[String]| names.iter().map(|n| n.strip_prefix(&format!("{m}_")).unwrap_or(n).to_string()).collect::<Vec<_>>().join(", ");
    let list: Vec<String> = loadable.iter().map(|(m, names)| format!("{m} ({})", verbs(m, names))).collect();
    Some(Tool {
        name: LOAD.into(),
        id: LOAD.into(),
        description: format!("{} {}", w.load_module, list.join("; ")),
        parameters: json!({
            "type": "object",
            // no enum: the list is in the description already, and a wrong name comes back as not_found
            "properties": {"modules": {"type": "array", "items": {"type": "string"}, "description": w.load_module_arg}},
            "required": ["modules"],
            "additionalProperties": false,
        }),
        risk: Risk::Read,
        confirm: false,
    })
}

/// The module ids a `load_module` call asks for, as the model sent them; `None` when the arguments are not
/// `{"modules": [ids]}`.
pub fn requested(arguments: &str) -> Option<Vec<String>> {
    let v: Value = serde_json::from_str(arguments).ok()?;
    let list = v.get("modules")?.as_array()?;
    list.iter().map(|m| m.as_str().map(str::to_string)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iris_core::actions::registry;

    fn p(label: &str, p: f32) -> Prediction {
        Prediction { label: label.into(), p }
    }

    fn all() -> Vec<&'static Action> {
        registry().all().iter().collect()
    }

    #[test]
    fn the_likely_modules_come_from_the_ranking_and_the_previous_request() {
        // "Stell einen Timer auf zehn Minuten", then "und noch einen Wecker": invented rankings
        let ranking = [p("timer_set", 0.81), p("alarm_set", 0.12), p("timer_query", 0.04)];
        assert_eq!(likely(&ranking, &[]), ["timer", "alarm"]);
        assert_eq!(likely(&[p("none", 0.9), p("list_add", 0.06)], &[p("list_add", 0.97)]), ["list"]);
        assert_eq!(likely(&[p("smalltalk_thanks", 0.9)], &[]), ["smalltalk"]);
        assert!(likely(&[p("weather", f32::NAN)], &[]).is_empty());
    }

    #[test]
    fn a_request_offers_its_likely_modules_and_the_base_and_can_load_the_rest() {
        let all = all();
        let offered = offered(&all, &["timer".to_string()]);
        let families: Vec<&str> = offered.iter().map(|a| a.family()).collect();
        assert!(families.contains(&"timer") && families.contains(&"memory") && families.contains(&"entry"));
        assert!(!families.contains(&"weather") && !families.contains(&"list"));
        let tools = tool::tools(&offered, "de");
        let rest = loadable(&all, &tools);
        assert!(rest.iter().any(|(m, names)| m == "list" && names.contains(&"list_add".to_string())));
        assert!(!rest.iter().any(|(m, _)| m == "timer" || m == "memory"));
        let load = load_tool(&rest, "en").unwrap().function();
        assert_eq!(load["function"]["name"], "load_module");
        let description = load["function"]["description"].as_str().unwrap();
        assert!(description.contains("weather (show, forecast, hourly)") && description.contains("list (lists,"), "{description}");
        assert!(load_tool(&[], "de").is_none());
    }

    #[test]
    fn only_a_list_of_module_names_is_a_load_request() {
        assert_eq!(requested(r#"{"modules": ["weather", "list"]}"#), Some(vec!["weather".to_string(), "list".to_string()]));
        assert_eq!(requested(r#"{"modules": "weather"}"#), None);
        assert_eq!(requested(r#"{"modules": [1]}"#), None);
        assert_eq!(requested("not json"), None);
    }
}
