//! The system instruction of the model. Its parts come in a fixed order:
//!
//! 1. the persona pack's text ([`crate::persona`]): who Iris is and how she speaks;
//! 2. the technical rules of `core/lang/agent/<code>.toml` (`rules`): the turn's clock, tools, confirmation;
//! 3. the memory, when there is some.
//!
//! The parts are separated by a blank line. A change of the pack changes only the first part.

use crate::persona::{self, Persona};
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

const DE: &str = include_str!("../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../lang/agent/en.toml");
/// Most bytes of what is known about the user that go into the instruction.
pub const MAX_MEMORY_BYTES: usize = 8 * 1024;

#[derive(Deserialize)]
struct Words {
    weekdays: Vec<String>,
    rules: String,
    memory: String,
}

fn words(lang: &str) -> &'static Words {
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| HashMap::from([("de", toml::from_str(DE).expect("lang/agent/de.toml is valid")), ("en", toml::from_str(EN).expect("lang/agent/en.toml is valid"))]));
    all.get(lang).unwrap_or_else(|| &all["en"])
}

/// The turn's clock: `now_ms` in the IANA time zone `zone`. `None` for an unknown zone.
pub fn clock(now_ms: i64, zone: &str) -> Option<Zoned> {
    let tz = TimeZone::get(zone).ok()?;
    Some(Timestamp::from_millisecond(now_ms).ok()?.to_zoned(tz))
}

/// The instruction for `lang` at `now` in the standard pack ([`persona::standard`]), with `memory` (what the user let
/// Iris keep about them) when there is some.
pub fn system(lang: &str, now: &Zoned, memory: &str) -> String {
    system_as(persona::standard(), lang, now, memory)
}

/// The instruction as [`system`] builds it, spoken as `persona`.
pub fn system_as(persona: &Persona, lang: &str, now: &Zoned, memory: &str) -> String {
    let mut text = persona.text(lang).to_string();
    text.push_str("\n\n");
    text.push_str(&rules(lang, now));
    let memory = memory.trim();
    if !memory.is_empty() {
        let mut end = memory.len().min(MAX_MEMORY_BYTES);
        while !memory.is_char_boundary(end) {
            end -= 1;
        }
        text.push_str("\n\n");
        text.push_str(&words(lang).memory);
        text.push('\n');
        text.push_str(&memory[..end]);
    }
    text
}

/// The technical rules for `lang` with the turn's clock filled in.
fn rules(lang: &str, now: &Zoned) -> String {
    let w = words(lang);
    let weekday = w.weekdays.get(now.weekday().to_monday_zero_offset() as usize).map_or("", String::as_str);
    w.rules
        .replace("{weekday}", weekday)
        .replace("{today}", &now.date().to_string())
        .replace("{time}", &now.strftime("%H:%M").to_string())
        .replace("{zone}", now.time_zone().iana_name().unwrap_or("UTC"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_instruction_carries_the_turns_clock() {
        let now = clock(1_795_006_800_000, "Europe/Berlin").unwrap();
        let de = system("de", &now, "");
        assert!(de.contains(&now.date().to_string()) && de.contains("Europe/Berlin") && de.contains(&now.strftime("%H:%M").to_string()));
        assert!(!de.contains('{'));
        let en = system("fr", &now, "");
        assert!(en.starts_with("You are Iris"));
    }

    #[test]
    fn memory_is_added_and_bounded() {
        let now = clock(0, "UTC").unwrap();
        assert!(!system("en", &now, "  ").contains("What you know"));
        let long = "ä".repeat(MAX_MEMORY_BYTES);
        let s = system("en", &now, &long);
        assert!(s.contains("What you know about the user:"));
        assert!(s.len() < MAX_MEMORY_BYTES + 2048);
    }

    use crate::persona::tests::probe;

    #[test]
    fn the_persona_comes_first_then_the_rules_then_the_memory() {
        let now = clock(1_795_006_800_000, "Europe/Berlin").unwrap();
        for lang in ["de", "en"] {
            let s = system(lang, &now, "likes tea");
            let rest = s.strip_prefix(persona::standard().text(lang)).expect("starts with the persona");
            let rest = rest.strip_prefix("\n\n").expect("a blank line after the persona");
            let rest = rest.strip_prefix(&rules(lang, &now)).expect("the rules follow the persona");
            assert_eq!(rest, format!("\n\n{}\nlikes tea", words(lang).memory));
        }
    }

    #[test]
    fn another_pack_changes_only_the_persona_part() {
        let now = clock(1_795_006_800_000, "Europe/Berlin").unwrap();
        let probe = probe();
        for lang in ["de", "en", "fr"] {
            let iris = system(lang, &now, "likes tea");
            let other = system_as(&probe, lang, &now, "likes tea");
            assert_ne!(iris, other);
            assert!(other.starts_with(probe.text(lang)));
            assert_eq!(iris.strip_prefix(persona::standard().text(lang)), other.strip_prefix(probe.text(lang)), "{lang}");
        }
    }

    #[test]
    fn the_rules_name_no_character() {
        let now = clock(0, "UTC").unwrap();
        for lang in ["de", "en"] {
            let rules = rules(lang, &now);
            for p in persona::all().iter().chain([&probe()]) {
                assert!(!rules.contains(p.name()), "lang/agent/{lang}.toml names {}", p.name());
            }
        }
    }

    #[test]
    fn every_language_names_seven_weekdays() {
        for lang in ["de", "en"] {
            assert_eq!(words(lang).weekdays.len(), 7);
        }
    }
}
