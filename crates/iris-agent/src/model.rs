//! The one model of the assistant and how much it thinks before it answers (docs/adr/0008, decision 14).
//!
//! What a model can do comes from its provider's catalog and is passed in by the host; nothing here guesses from a name.

use crate::provider::Provider;
use crate::router::Difficulty;
use iris_cloud::plain::{Reasoning, EFFORTS};
use serde::{Deserialize, Deserializer, Serialize};

/// The model the user chose, with what its provider's catalog says about thinking.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRef {
    pub provider: Provider,
    pub model: String,
    /// It can think before it answers, and that can be switched off.
    #[serde(default)]
    pub thinks: bool,
    /// The levels it takes, in any order. Empty: it only thinks or does not.
    #[serde(default)]
    pub levels: Vec<String>,
}

/// The user's setting for thinking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Thinking {
    /// Only for hard requests, and then as little as the model allows: not for small talk or a short answer either.
    Auto,
    Off,
    /// As the model does it when nothing is said about it.
    On,
    /// Always this level, one of [`EFFORTS`].
    Level(String),
}

impl Thinking {
    /// `auto`, `off`, `on` or a level of [`EFFORTS`].
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "off" => Some(Self::Off),
            "on" => Some(Self::On),
            level => EFFORTS.contains(&level).then(|| Self::Level(level.into())),
        }
    }
}

impl<'de> Deserialize<'de> for Thinking {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        Self::parse(&value).ok_or_else(|| serde::de::Error::custom("unknown setting for thinking"))
    }
}

/// How much the model thinks about one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    /// What the provider is told.
    pub reasoning: Reasoning,
    /// The same for the host: `off`, `on` or a level. `None`: the model cannot think, and nothing is said about it.
    pub name: Option<String>,
    /// The level the user fixed and this model does not have; it does not think instead.
    pub unknown: Option<String>,
}

impl Level {
    /// Whether the model thinks before it answers. Not when it cannot, or when nobody told it.
    pub fn thinks(&self) -> bool {
        self.name.as_deref().is_some_and(|name| !["off", "none"].contains(&name))
    }
}

/// The level for a request of `difficulty`.
pub fn level(model: &ModelRef, thinking: &Thinking, difficulty: Difficulty) -> Level {
    let is = |reasoning, name: &str| Level { reasoning, name: Some(name.into()), unknown: None };
    let (off, on) = (is(Reasoning::Off, "off"), is(Reasoning::Default, "on"));
    let effort = |level: &str| is(Reasoning::Effort(level.into()), level);
    // the other providers are never told anything about thinking (`provider.rs`), so no level is claimed for them
    if !model.thinks || model.provider != Provider::Venice {
        return Level { reasoning: Reasoning::Default, name: None, unknown: None };
    }
    let has = |level: &str| model.levels.iter().any(|l| l == level);
    match thinking {
        Thinking::Off => off,
        Thinking::On => on,
        Thinking::Level(l) if has(l) => effort(l),
        Thinking::Level(l) => Level { unknown: Some(l.clone()), ..off },
        Thinking::Auto if difficulty != Difficulty::Hard => off,
        Thinking::Auto => EFFORTS.iter().find(|l| **l != "none" && has(l)).map_or(on, |l| effort(l)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Difficulty::{Easy, Hard, Normal, Talk};

    fn model(thinks: bool, levels: &[&str]) -> ModelRef {
        ModelRef { provider: Provider::Venice, model: "m".into(), thinks, levels: levels.iter().map(|l| l.to_string()).collect() }
    }

    /// The level's name for an easy, a normal and a hard request.
    fn names(model: &ModelRef, setting: &str) -> [Option<String>; 3] {
        [Easy, Normal, Hard].map(|d| level(model, &Thinking::parse(setting).unwrap(), d).name)
    }

    #[test]
    fn talk_is_answered_like_an_easy_request() {
        for m in [model(true, &["low"]), model(true, &[]), model(false, &[])] {
            for setting in ["auto", "off", "on", "low"] {
                let t = Thinking::parse(setting).unwrap();
                assert_eq!(level(&m, &t, Talk), level(&m, &t, Easy), "{setting}");
            }
        }
    }

    fn all(name: &str) -> [Option<String>; 3] {
        [name, name, name].map(|n| Some(n.to_string()))
    }

    #[test]
    fn a_model_with_levels_thinks_as_little_as_it_can_about_hard_requests() {
        // the catalog's order says nothing, and `none` is no thinking
        let m = model(true, &["high", "none", "medium", "low"]);
        assert_eq!(names(&m, "off"), all("off"));
        assert_eq!(names(&m, "on"), all("on"));
        assert_eq!(names(&m, "auto"), [Some("off".into()), Some("off".into()), Some("low".into())]);
        assert_eq!(names(&m, "medium"), all("medium"));
        assert_eq!(names(&m, "none"), all("none"));
        assert_eq!(level(&m, &Thinking::Auto, Hard).reasoning, Reasoning::Effort("low".into()));
    }

    #[test]
    fn a_model_without_levels_thinks_its_own_way_about_hard_requests() {
        for m in [model(true, &[]), model(true, &["none"])] {
            assert_eq!(names(&m, "off"), all("off"));
            assert_eq!(names(&m, "on"), all("on"));
            assert_eq!(names(&m, "auto"), [Some("off".into()), Some("off".into()), Some("on".into())]);
            assert_eq!(level(&m, &Thinking::Auto, Hard).reasoning, Reasoning::Default);
        }
    }

    #[test]
    fn a_model_that_cannot_think_is_told_nothing() {
        let nothing = Level { reasoning: Reasoning::Default, name: None, unknown: None };
        let elsewhere = ModelRef { provider: Provider::OpenRouter, ..model(true, &["low"]) };
        for m in [model(false, &[]), model(false, &["low"]), elsewhere] {
            for setting in ["off", "on", "auto", "low"] {
                for d in [Easy, Normal, Hard] {
                    assert_eq!(level(&m, &Thinking::parse(setting).unwrap(), d), nothing, "{setting}, {d:?}");
                }
            }
        }
    }

    #[test]
    fn a_level_the_model_does_not_have_is_off_and_said() {
        for m in [model(true, &["low"]), model(true, &[])] {
            for d in [Easy, Normal, Hard] {
                let l = level(&m, &Thinking::Level("high".into()), d);
                assert_eq!(l, Level { reasoning: Reasoning::Off, name: Some("off".into()), unknown: Some("high".into()) });
            }
        }
    }

    #[test]
    fn a_setting_that_does_not_exist_is_refused() {
        for v in ["", "turbo", "AUTO", "default"] {
            assert_eq!(Thinking::parse(v), None, "{v:?}");
        }
    }
}
