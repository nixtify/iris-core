//! The system instruction of the model. Its parts come in a fixed order:
//!
//! 1. the character ([`crate::persona::Character`]): the persona pack's text, the texts of the chosen steps of its
//!    dials, and on the next line the sentence for its form of address (`core/lang/agent/<code>.toml`, `address`);
//! 2. the fixed rules (`fixed`), which hold for every pack and say that they come before it, with the sentence
//!    `may_decline` when a chosen step allows that;
//! 3. the technical rules (`rules`): the turn's clock, tools, confirmation;
//! 4. the guidance of the offered modules ([`crate::guidance`]), when one has any;
//! 5. the memory, when there is some;
//! 6. how to speak when the answer is read aloud (`[conversation]`, [`crate::conversation`]);
//! 7. the sentence about placeholders (`[privacy]`), when names are hidden ([`crate::veil`]);
//! 8. the open confirmations ([`crate::confirm`]), when there are some.
//!
//! The parts are separated by a blank line. Another pack or another position of a dial changes only the first part, and
//! in the second whether the sentence `may_decline` is there.

use crate::budget;
use crate::persona::{self, Address, Character};
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

const DE: &str = include_str!("../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../lang/agent/en.toml");
/// Most bytes of what is known about the user that go into the instruction.
pub const MAX_MEMORY_BYTES: usize = budget::MEMORY_BYTES;

#[derive(Deserialize)]
struct Words {
    weekdays: Vec<String>,
    fixed: String,
    may_decline: String,
    rules: String,
    drafts: String,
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
    system_as(&Character::new(persona::standard()), lang, now, false, guidance, memory)
}

/// The instruction as [`system`] builds it, spoken as `character`. `drafts`: the host shows drafts, so notes and lists are
/// tidied there and no yes is asked before.
pub fn system_as(character: &Character, lang: &str, now: &Zoned, drafts: bool, guidance: &str, memory: &str) -> String {
    let mut text = opening(character, lang);
    text.push_str("\n\n");
    text.push_str(&words(lang).fixed);
    if character.may_decline() {
        text.push('\n');
        text.push_str(&words(lang).may_decline);
    }
    text.push_str("\n\n");
    text.push_str(&rules(lang, now));
    if drafts {
        text.push('\n');
        text.push_str(&words(lang).drafts);
    }
    if !guidance.is_empty() {
        text.push_str("\n\n");
        text.push_str(guidance);
    }
    let memory = kept(memory);
    if !memory.is_empty() {
        text.push_str("\n\n");
        text.push_str(&words(lang).memory);
        text.push('\n');
        text.push_str(memory);
    }
    text
}

/// The part of the memory that has room in the instruction.
pub(crate) fn kept(memory: &str) -> &str {
    let memory = memory.trim();
    let mut end = memory.len().min(MAX_MEMORY_BYTES);
    while !memory.is_char_boundary(end) {
        end -= 1;
    }
    &memory[..end]
}

/// The sentence that tells the model how to address the user.
pub fn address(lang: &str, address: Address) -> &'static str {
    words(lang).address.sentence(address)
}

/// The part a pack decides: its text, its chosen steps and the sentence for its form of address.
pub(crate) fn opening(character: &Character, lang: &str) -> String {
    format!("{}\n{}", character.text(lang), address(lang, character.address()))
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

    use crate::persona::tests::{combinations, probe};

    #[test]
    fn the_persona_comes_first_then_the_address_the_rules_the_guidance_and_the_memory() {
        let now = clock(1_795_006_800_000, "Europe/Berlin").unwrap();
        for lang in ["de", "en"] {
            let s = system(lang, &now, "timer: Look first.", "likes tea");
            let rest = s.strip_prefix(&Character::new(persona::standard()).text(lang)).expect("starts with the persona and its dials");
            let rest = rest.strip_prefix(&format!("\n{}", words(lang).address.informal)).expect("the form of address follows the persona");
            let rest = rest.strip_prefix(&format!("\n\n{}", words(lang).fixed)).expect("the fixed rules follow the form of address");
            let rest = rest.strip_prefix("\n\n").expect("a blank line before the rules");
            let rest = rest.strip_prefix(&rules(lang, &now)).expect("the technical rules follow the fixed ones");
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
                let s = system_as(&Character::new(p), lang, &now, false, "", "");
                assert_eq!((s.matches(said.as_str()).count(), s.matches(other.as_str()).count()), (1, 0), "{} in {lang}", p.id());
            }
        }
    }

    /// Whatever a pack says and wherever its dials stand: what follows the character is the same, but for the one
    /// sentence `may_decline`. The probe pack says never to mention a time; the fixed rules come after it all the same.
    #[test]
    fn no_pack_and_no_dial_changes_what_follows_the_character() {
        let now = clock(1_795_006_800_000, "Europe/Berlin").unwrap();
        let probe = probe();
        let (mut count, mut declining) = (0, 0);
        for lang in ["de", "en", "fr"] {
            let w = words(lang);
            let after = format!("\n\n{}\n\nlikes order\n\n{}\nlikes tea", rules(lang, &now), w.memory);
            for c in persona::all().iter().chain([&probe]).flat_map(combinations).flat_map(|c| [Address::Informal, Address::Formal].map(|a| c.clone().addressing(a))) {
                let s = system_as(&c, lang, &now, false, "likes order", "likes tea");
                let rest = s.strip_prefix(&opening(&c, lang)).expect("the character comes first");
                let decline = if c.may_decline() { format!("\n{}", w.may_decline) } else { String::new() };
                assert_eq!(rest, format!("\n\n{}{decline}{after}", w.fixed), "{c:?} in {lang}");
                for step in c.steps() {
                    assert!(s.contains(step.text(lang)), "{c:?} in {lang}");
                    // what the menu shows never reaches the model
                    assert!(step.example(lang).is_none_or(|e| !s.contains(e)), "{c:?} in {lang}");
                }
                count += 1;
                declining += usize::from(c.may_decline());
            }
        }
        // iris 3 * 3 * 3, tilvar 3, probe 2, in three languages and both forms of address; 9 of iris and one of probe may
        // decline
        assert_eq!((count, declining), (32 * 3 * 2, 10 * 3 * 2));
    }

    #[test]
    fn the_standard_dials_are_what_speaks_without_a_choice() {
        let now = clock(0, "UTC").unwrap();
        for lang in ["de", "en"] {
            let iris = Character::new(persona::standard());
            assert!(!iris.may_decline());
            assert_eq!(system(lang, &now, "", ""), system_as(&iris, lang, &now, false, "", ""));
        }
    }

    #[test]
    fn the_rules_name_no_character() {
        let now = clock(0, "UTC").unwrap();
        for lang in ["de", "en"] {
            let rules = format!("{}{}{}", words(lang).fixed, words(lang).may_decline, rules(lang, &now));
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
