use super::*;
use crate::tokens;

#[path = "persona/dial_tests.rs"]
mod dials;
#[path = "persona/imported_tests.rs"]
mod imports;

const PROBE: &str = include_str!("../tests/data/personas/probe/persona.toml");
const PROBE_EN: &str = include_str!("../tests/data/personas/probe/persona.en.md");

fn parse(toml: &str, texts: &[(&str, &str)]) -> Result<Persona, Refused> {
    Persona::parse("probe", toml, texts, config())
}

/// Every mistake of a refused pack: its place in one string, and the problem.
fn faults(pack: Result<Persona, Refused>) -> Vec<(String, Problem)> {
    let refused = pack.expect_err("the pack should be refused");
    assert_eq!(refused.pack, "probe");
    places(refused.faults)
}

fn places(faults: Vec<Fault>) -> Vec<(String, Problem)> {
    let place = |at: &Place| {
        let dial = at.id.clone().or(at.dial.map(|n| n.to_string()));
        [dial, at.step.map(|n| n.to_string()), at.field.clone(), at.lang.clone()].into_iter().flatten().collect::<Vec<_>>().join("/")
    };
    faults.into_iter().map(|f| (place(&f.at), f.problem)).collect()
}

/// One mistake, written as `faults` gives it.
fn one(place: &str, problem: Problem) -> Vec<(String, Problem)> {
    vec![(place.to_string(), problem)]
}

/// The invented second pack of the tests (tests/data/personas/probe), English only.
pub(crate) fn probe() -> Arc<Persona> {
    Arc::new(parse(PROBE, &[("en", PROBE_EN)]).unwrap())
}

/// `persona` with its dials in every combination of their steps.
pub(crate) fn combinations(persona: &Arc<Persona>) -> Vec<Character> {
    persona.dials().iter().fold(vec![Character::new(persona)], |all, dial| {
        all.iter().flat_map(|c| (0..dial.steps().len()).map(|step| c.clone().with(dial.id(), step).unwrap())).collect()
    })
}

/// The probe pack's toml with the line that starts with `key` taken out.
fn without(key: &str) -> String {
    PROBE.lines().filter(|l| !l.starts_with(key)).collect::<Vec<_>>().join("\n")
}

#[test]
fn every_shipped_pack_loads_and_the_standard_one_exists() {
    assert!(!all().is_empty());
    for p in all() {
        assert!(p.languages().any(|l| l == FALLBACK), "{}", p.id());
    }
    assert_eq!(standard().id(), config().standard);
}

#[test]
fn the_probe_pack_loads_with_every_field() {
    let p = probe();
    assert_eq!((p.id(), p.name(), p.address(), p.dials().len()), ("probe", "Probe", Address::Formal, 1));
    assert_eq!(p.disposition(), Disposition { steps: 1, sentences: 2 });
    assert_eq!((p.voice(), p.avatar()), (Some("probe-voice"), Some("probe.png")));
    assert_eq!(p.text("en"), PROBE_EN.trim());
}

#[test]
fn optional_fields_take_their_defaults() {
    let toml = "id = \"probe\"\nname = \"Probe\"\naddress = \"informal\"\nlanguages = [\"en\"]\n";
    let p = Arc::new(parse(toml, &[("en", PROBE_EN)]).unwrap());
    assert!(p.dials().is_empty(), "a pack without dials is valid");
    assert_eq!(Character::new(&p).text("en"), PROBE_EN.trim());
    assert_eq!(p.disposition(), Disposition::default());
    assert_eq!((p.voice(), p.avatar()), (None, None));
}

#[test]
fn a_missing_required_field_is_named() {
    for field in ["id", "name", "address"] {
        let line = PROBE.lines().find(|l| l.starts_with(&format!("{field} ="))).unwrap();
        assert_eq!(faults(parse(&PROBE.replacen(line, "", 1), &[("en", PROBE_EN)])), one(field, Problem::Missing));
    }
    // the rest is checked in the languages of the texts then
    assert_eq!(faults(parse(&without("languages ="), &[("en", PROBE_EN)])), one("languages", Problem::Missing));
}

#[test]
fn a_wrong_field_is_refused() {
    let wrong = |from: &str, to: &str| faults(parse(&PROBE.replacen(from, to, 1), &[("en", PROBE_EN)]));
    assert_eq!(wrong("address =", "mood = 3\naddress ="), one("mood", Problem::Unknown));
    // self-will is a dial now, not a field of its own
    assert_eq!(wrong("address =", "self_will = 0\naddress ="), one("self_will", Problem::Unknown));
    assert_eq!(wrong("\"formal\"", "\"Sie\""), one("address", Problem::Address));
    assert_eq!(wrong("steps = 1", "steps = 4"), one("disposition.steps", Problem::Range { value: 4, min: 0, max: 3 }));
    assert_eq!(wrong("sentences = 2", "sentence = 2"), one("disposition.sentence", Problem::Unknown));
    assert_eq!(wrong("name = \"Probe\"", "name = \" \""), one("name", Problem::Empty));
    assert_eq!(wrong("name = \"Probe\"", "name = 7"), one("name", Problem::Kind { expected: "text" }));
    assert_eq!(wrong("name = \"Probe\"", "name = \"Pro\\nbe\""), one("name", Problem::Lines));
    assert_eq!(wrong("\"Probe\"", &format!("\"{}\"", "ä".repeat(25))), one("name", Problem::TooLong { len: 25, max: 24 }));
    assert_eq!(wrong("[\"en\"]", "\"en\""), one("languages", Problem::Kind { expected: "list" }));
    // the text of a shipped pack is in its own file
    assert_eq!(wrong("address =", "text = { en = \"x\" }\naddress ="), one("text", Problem::Unknown));
}

#[test]
fn every_mistake_is_named_not_only_the_first() {
    let toml = without("address =").replace("\"Probe\"", "\"\"").replace("steps = 1", "steps = 9").replace("label = { en = \"High\" }", "lable = { en = \"High\" }");
    let expected = [
        ("name", Problem::Empty),
        ("address", Problem::Missing),
        ("disposition.steps", Problem::Range { value: 9, min: 0, max: 3 }),
        ("pitch/1/label", Problem::Missing),
        ("pitch/1/lable", Problem::Unknown),
    ];
    assert_eq!(faults(parse(&toml, &[("en", PROBE_EN)])), expected.map(|(at, problem)| (at.to_string(), problem)));
}

#[test]
fn a_message_names_the_pack_and_every_place() {
    let toml = without("address =").replace("label = { en = \"High\" }", "label = { en = \"\" }").replace("voice = \"probe-voice\"", "voice = [1]");
    let message = parse(&toml, &[("en", PROBE_EN)]).unwrap_err().to_string();
    assert_eq!(message, "persona pack probe:\n`address` is missing\n`voice` must be a text\ndial `pitch`, step 1: `label.en` is empty");
}

#[test]
fn what_is_no_toml_is_named_with_its_line() {
    let faults = faults(parse("id = \"probe\"\nname = Probe\n", &[("en", PROBE_EN)]));
    assert!(matches!(&faults[..], [(at, Problem::Syntax { line: 2, .. })] if at.is_empty()), "{faults:?}");
}

#[test]
fn the_id_is_plain_and_its_directory() {
    let other = Persona::parse("other", PROBE, &[("en", PROBE_EN)], config()).unwrap_err();
    assert_eq!(places(other.faults), one("id", Problem::Directory));
    let id = |id: &str| faults(parse(&PROBE.replace("id = \"probe\"", &format!("id = \"{id}\"")), &[("en", PROBE_EN)]));
    assert_eq!(id(""), one("id", Problem::Empty));
    for bad in ["Probe", "pro be", "../probe", "probe_2", "größe"] {
        assert_eq!(id(bad), one("id", Problem::Id), "{bad}");
    }
    assert_eq!(id(&"a".repeat(41)), one("id", Problem::TooLong { len: 41, max: 40 }));
}

#[test]
fn languages_and_texts_must_match_and_english_is_required() {
    let speaks = |languages: &str, texts: &[&str]| {
        let toml = format!("id = \"probe\"\nname = \"Probe\"\naddress = \"formal\"\nlanguages = {languages}\n");
        parse(&toml, &texts.iter().map(|code| (*code, PROBE_EN)).collect::<Vec<_>>())
    };
    assert_eq!(faults(speaks("[\"de\"]", &["de"])), one("languages/en", Problem::Missing));
    assert_eq!(faults(speaks("[\"de\", \"en\"]", &["en"])), one("text/de", Problem::Missing));
    assert_eq!(faults(speaks("[\"en\"]", &["de", "en"])), one("text/de", Problem::Unlisted));
    assert_eq!(faults(speaks("[\"en\", \"en\"]", &["en"])), one("languages/en", Problem::Twice));
    for bad in ["EN", "e", "engl", "e1", ""] {
        let found = faults(speaks(&format!("[\"en\", \"{bad}\"]"), &["en"]));
        assert_eq!(found, one(&format!("languages/{bad}"), Problem::Language), "{bad}");
    }
    assert_eq!(faults(parse(PROBE, &[("en", " \n")])), one("text/en", Problem::Empty));
}

#[test]
fn a_text_over_the_budget_is_refused() {
    let toml = "id = \"probe\"\nname = \"Probe\"\naddress = \"formal\"\nlanguages = [\"en\"]\n";
    let max = config().max_tokens;
    let fits = "a".repeat(max * 3);
    assert!(parse(toml, &[("en", &fits)]).is_ok());
    let long = "a".repeat(max * 3 + 1);
    assert_eq!(faults(parse(toml, &[("en", &long)])), one("text/en", Problem::Budget { tokens: max + 1, max }));
}

#[test]
fn a_language_without_its_own_text_gets_the_english_one() {
    let p = probe();
    assert_eq!(p.text("de"), p.text("en"));
    let iris = standard();
    assert_eq!(iris.text("fr"), iris.text(FALLBACK));
    assert_ne!(iris.text("de"), iris.text(FALLBACK));
}

/// `tokens_max` is the number the loader checked the budget with: no position of the dials takes more, one takes as much.
#[test]
fn the_most_tokens_of_a_pack_hold_for_every_position_of_its_dials() {
    let probe = probe();
    for p in all().iter().chain([&probe]) {
        for lang in ["de", "en", "fr"] {
            let taken = combinations(p).iter().map(|c| tokens::estimate(&c.text(lang))).max();
            assert_eq!(taken, Some(p.tokens_max(lang)), "{} in {lang}", p.id());
            assert!(p.tokens_max(lang) <= config().max_tokens);
        }
    }
}
