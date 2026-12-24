//! A module's guidance for the model: the body of its `modules/<id>/SKILL.md` (modules/README.md), such as which lookups
//! belong together. The model gets it when it gets the module's tools, and once: for the modules offered from the start
//! in the system instruction ([`crate::prompt`]), for one loaded later in the result of `load_module`.

use crate::budget;
use crate::tokens;
use iris_core::actions::Action;
use iris_core::modules;

/// Most estimated tokens ([`tokens::estimate`]) of one module's guidance. A test holds every module to it.
pub const MAX_TOKENS: usize = 300;
/// Most estimated tokens of all guidance in the system instruction together, with the modules' ids.
pub const MAX_OFFERED_TOKENS: usize = budget::GUIDANCE;

/// Where the guidance of a module comes from: its id to its text. [`of`], except in tests.
pub(crate) type Source = fn(&str) -> Option<&'static str>;

/// The guidance of module `id`; `None` for a module without one.
pub fn of(id: &str) -> Option<&'static str> {
    modules::get(id)?.skill.as_ref().map(|s| s.body.as_str())
}

/// The guidance of the modules offered from the start.
#[derive(Debug, Default, PartialEq)]
pub struct Offered {
    /// One paragraph per module, `<id>: <guidance>`. Empty when none of them has guidance.
    pub text: String,
    /// The modules whose guidance had no room, for the log.
    pub left_out: Vec<String>,
}

/// The guidance of the modules of `actions`, the actions on offer: those of `likely` in its order, then the others. From
/// the first one that would exceed [`MAX_OFFERED_TOKENS`] on, the rest is left out, so a less likely module never takes
/// the place of a likelier one.
pub fn offered(actions: &[&Action], likely: &[String]) -> Offered {
    offered_from(of, actions, likely)
}

pub(crate) fn offered_from(source: Source, actions: &[&Action], likely: &[String]) -> Offered {
    let has_actions = |id: &str| actions.iter().any(|a| a.family() == id);
    let mut ids: Vec<&str> = Vec::new();
    for id in likely.iter().map(String::as_str).filter(|id| has_actions(id)).chain(actions.iter().map(|a| a.family())) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let mut out = Offered::default();
    for (id, text) in ids.into_iter().filter_map(|id| Some((id, source(id)?))) {
        let gap = if out.text.is_empty() { "" } else { "\n" };
        let longer = format!("{}{gap}{id}: {text}", out.text);
        if out.left_out.is_empty() && tokens::estimate(&longer) <= MAX_OFFERED_TOKENS {
            out.text = longer;
        } else {
            out.left_out.push(id.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use iris_core::actions::registry;

    /// The actions of these modules, in the registry's order.
    fn actions(ids: &[&str]) -> Vec<&'static Action> {
        registry().all().iter().filter(|a| ids.contains(&a.family())).collect()
    }

    fn likely(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn the_guidance_of_every_module_fits_its_budget() {
        for m in modules::all() {
            if let Some(text) = of(&m.id) {
                let tokens = tokens::estimate(text);
                assert!(tokens <= MAX_TOKENS, "modules/{}/SKILL.md has about {tokens} tokens, at most {MAX_TOKENS} are allowed", m.id);
            }
        }
        assert!(of("school").is_some() && of("reminder").is_some());
        assert_eq!((of("timer"), of("teleport")), (None, None));
    }

    #[test]
    fn likely_modules_come_first_and_each_module_once() {
        let source: Source = |id| (id != "clock").then_some("Look first.");
        let found = offered_from(source, &actions(&["alarm", "clock", "memory", "timer"]), &likely(&["timer", "alarm", "timer"]));
        assert_eq!(found, Offered { text: "timer: Look first.\nalarm: Look first.\nmemory: Look first.".into(), left_out: vec![] });
    }

    #[test]
    fn a_module_without_an_action_on_offer_gets_none() {
        let source: Source = |_| Some("Look first.");
        assert_eq!(offered_from(source, &actions(&["timer"]), &likely(&["weather", "smalltalk"])).text, "timer: Look first.");
        assert_eq!(offered_from(source, &[], &likely(&["weather"])), Offered::default());
    }

    #[test]
    fn what_exceeds_the_budget_is_left_out_from_the_least_likely_on() {
        // three bytes are one token: "timer: " and the text are 300 tokens, the next two with their line breaks as well
        let long: Source = |id| match id {
            "timer" => Some("a".repeat(893).leak()),
            "alarm" | "weather" => Some("b".repeat(890 - id.len() + "alarm".len()).leak()),
            _ => Some("Short."),
        };
        let all = actions(&["alarm", "memory", "timer", "weather"]);
        let found = offered_from(long, &all, &likely(&["timer", "alarm", "weather"]));
        assert_eq!(found.text, format!("timer: {}\nalarm: {}", "a".repeat(893), "b".repeat(890)));
        // memory's would still fit, but the likelier weather had no room
        assert_eq!(found.left_out, ["weather", "memory"]);
        // another ranking, another choice
        assert_eq!(offered_from(long, &all, &likely(&["weather", "memory", "alarm"])).left_out, ["timer"]);
    }

    #[test]
    fn the_budget_is_met_exactly_and_not_exceeded_by_a_byte() {
        let exact: Source = |_| Some("a".repeat(MAX_OFFERED_TOKENS * 3 - "timer: ".len()).leak());
        let over: Source = |_| Some("a".repeat(MAX_OFFERED_TOKENS * 3 - "timer: ".len() + 1).leak());
        assert_eq!(offered_from(exact, &actions(&["timer"]), &[]).left_out, Vec::<String>::new());
        assert_eq!(offered_from(over, &actions(&["timer"]), &[]), Offered { text: String::new(), left_out: vec!["timer".into()] });
    }
}
