//! The system instruction of the model. Its parts come in a fixed order:
//!
//! 1. the persona pack's text ([`crate::persona`]): who Iris is and how she speaks; on the next line the sentence for
//!    its form of address (`core/lang/agent/<code>.toml`, `address`);
//! 2. the technical rules of `core/lang/agent/<code>.toml` (`rules`): the turn's clock, tools, confirmation;
//! 3. the guidance of the offered modules ([`crate::guidance`]), when one has any;
//! 4. the memory, when there is some;
//! 5. the sentence about placeholders (`[privacy]`), when names are hidden ([`crate::veil`]).
//!
//! The parts are separated by a blank line. A change of the pack changes only the first part.

use crate::persona::{self, Address, Persona};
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
    address: AddressWords,
}

/// One sentence per form of address. Both are required: a language without one does not load.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddressWords {
    informal: String,
    formal: String,
}

impl AddressWords {
    fn sentence(&self, address: Address) -> &str {
        match address {
            Address::Informal => &self.informal,
            Address::Formal => &self.formal,
        }
    }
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

/// The instruction for `lang` at `now` in the standard pack ([`persona::standard`]), with the modules' `guidance`
/// ([`crate::guidance::Offered::text`]) and `memory` (what the user let Iris keep about them) when there is some.
pub fn system(lang: &str, now: &Zoned, guidance: &str, memory: &str) -> String {
    system_as(persona::standard(), lang, now, guidance, memory)
}

/// The instruction as [`system`] builds it, spoken as `persona`.
pub fn system_as(persona: &Persona, lang: &str, now: &Zoned, guidance: &str, memory: &str) -> String {
    let mut text = character(persona, lang);
    text.push_str("\n\n");
    text.push_str(&rules(lang, now));
    if !guidance.is_empty() {
        text.push_str("\n\n");
        text.push_str(guidance);
    }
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

/// The part a pack decides: its text and the sentence for its form of address.
fn character(persona: &Persona, lang: &str) -> String {
    format!("{}\n{}", persona.text(lang), words(lang).address.sentence(persona.address()))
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
        let de = system("de", &now, "", "");
        assert!(de.contains(&now.date().to_string()) && de.contains("Europe/Berlin") && de.contains(&now.strftime("%H:%M").to_string()));
        assert!(!de.contains('{'));
        let en = system("fr", &now, "", "");
        assert!(en.starts_with(persona::standard().text("en")));
    }

    #[test]
    fn memory_is_added_and_bounded() {
        let now = clock(0, "UTC").unwrap();
        assert!(!system("en", &now, "", "  ").contains("What you know"));
        let long = "ä".repeat(MAX_MEMORY_BYTES);
        let s = system("en", &now, "", &long);
        assert!(s.contains("What you know about the user:"));
        assert_eq!(s.len(), system("en", &now, "", "").len() + "\n\nWhat you know about the user:\n".len() + MAX_MEMORY_BYTES);
    }

    use crate::persona::tests::probe;

    #[test]
    fn the_persona_comes_first_then_the_address_the_rules_the_guidance_and_the_memory() {
        let now = clock(1_795_006_800_000, "Europe/Berlin").unwrap();
        for lang in ["de", "en"] {
            let s = system(lang, &now, "timer: Look first.", "likes tea");
            let rest = s.strip_prefix(persona::standard().text(lang)).expect("starts with the persona");
            let rest = rest.strip_prefix(&format!("\n{}", words(lang).address.informal)).expect("the form of address follows the persona");
            let rest = rest.strip_prefix("\n\n").expect("a blank line before the rules");
            let rest = rest.strip_prefix(&rules(lang, &now)).expect("the rules follow the form of address");
            assert_eq!(rest, format!("\n\ntimer: Look first.\n\n{}\nlikes tea", words(lang).memory));
            // without guidance there is no empty paragraph in its place
            assert_eq!(system(lang, &now, "", "likes tea"), s.replace("timer: Look first.\n\n", ""));
        }
    }

    #[test]
    fn every_language_has_a_sentence_for_each_form_of_address() {
        let now = clock(0, "UTC").unwrap();
        for lang in ["de", "en"] {
            let w = &words(lang).address;
            assert!(!w.informal.trim().is_empty() && !w.formal.trim().is_empty(), "lang/agent/{lang}.toml");
            assert_ne!(w.informal, w.formal, "lang/agent/{lang}.toml");
            for p in persona::all() {
                let (said, other) = match p.address() {
                    Address::Informal => (&w.informal, &w.formal),
                    Address::Formal => (&w.formal, &w.informal),
                };
                let s = system_as(p, lang, &now, "", "");
                assert_eq!((s.matches(said.as_str()).count(), s.matches(other.as_str()).count()), (1, 0), "{} in {lang}", p.id());
            }
        }
    }

    #[test]
    fn another_pack_changes_only_its_text_and_the_address() {
        let now = clock(1_795_006_800_000, "Europe/Berlin").unwrap();
        let standard = persona::standard();
        let probe = probe();
        let others: Vec<&Persona> = persona::all().iter().filter(|p| p.id() != standard.id()).chain([&probe]).collect();
        assert!(others.iter().any(|p| p.id() != probe.id() && p.address() != standard.address()), "a second shipped pack addresses the user differently");
        for lang in ["de", "en", "fr"] {
            let first = system(lang, &now, "", "likes tea");
            let rest = first.strip_prefix(&character(standard, lang)).expect("the persona and the address");
            assert_eq!(rest, format!("\n\n{}\n\n{}\nlikes tea", rules(lang, &now), words(lang).memory));
            for p in &others {
                let other = system_as(p, lang, &now, "", "likes tea");
                assert_ne!(p.text(lang), standard.text(lang));
                assert_eq!(other.strip_prefix(&character(p, lang)), Some(rest), "{} in {lang}", p.id());
            }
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
