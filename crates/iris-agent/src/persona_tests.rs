use super::*;

#[path = "persona/dial_tests.rs"]
mod dials;

const PROBE: &str = include_str!("../tests/data/personas/probe/persona.toml");
const PROBE_EN: &str = include_str!("../tests/data/personas/probe/persona.en.md");

fn parse(toml: &str, texts: &[(&str, &str)]) -> Result<Persona, Error> {
    Persona::parse("probe", toml, texts, config())
}

/// The invented second pack of the tests (tests/data/personas/probe), English only.
pub(crate) fn probe() -> Persona {
    parse(PROBE, &[("en", PROBE_EN)]).unwrap()
}

/// `persona` with its dials in every combination of their steps.
pub(crate) fn combinations(persona: &Persona) -> Vec<Character<'_>> {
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
    let p = parse(toml, &[("en", PROBE_EN)]).unwrap();
    assert!(p.dials().is_empty(), "a pack without dials is valid");
    assert_eq!(Character::new(&p).text("en"), PROBE_EN.trim());
    assert_eq!(p.disposition(), Disposition::default());
    assert_eq!((p.voice(), p.avatar()), (None, None));
}

#[test]
fn a_missing_required_field_is_named() {
    for field in ["id", "name", "address", "languages"] {
        let err = parse(&without(&format!("{field} =")), &[("en", PROBE_EN)]).unwrap_err();
        assert_eq!(err, Error::Missing { pack: "probe".into(), field }, "{field}");
        assert!(err.to_string().contains(&format!("`{field}`")), "{err}");
    }
}

#[test]
fn a_wrong_field_is_refused() {
    let unknown = format!("{PROBE}\nmood = 3\n");
    assert!(matches!(parse(&unknown, &[("en", PROBE_EN)]), Err(Error::Toml { .. })));
    let address = PROBE.replace("\"formal\"", "\"Sie\"");
    assert!(matches!(parse(&address, &[("en", PROBE_EN)]), Err(Error::Toml { .. })));
    // self-will is a dial now, not a field of its own
    let will = PROBE.replace("address =", "self_will = 0\naddress =");
    assert!(matches!(parse(&will, &[("en", PROBE_EN)]), Err(Error::Toml { .. })));
    let steps = PROBE.replace("steps = 1", "steps = 4");
    assert!(matches!(parse(&steps, &[("en", PROBE_EN)]), Err(Error::Range { field: "disposition.steps", .. })));
    let name = PROBE.replace("name = \"Probe\"", "name = \" \"");
    assert_eq!(parse(&name, &[("en", PROBE_EN)]), Err(Error::Empty { pack: "probe".into(), field: "name" }));
}

#[test]
fn the_id_must_be_its_directory() {
    let err = Persona::parse("other", PROBE, &[("en", PROBE_EN)], config()).unwrap_err();
    assert_eq!(err, Error::Id { pack: "other".into(), id: "probe".into() });
}

#[test]
fn languages_and_texts_must_match_and_english_is_required() {
    let de_only = PROBE.replace("[\"en\"]", "[\"de\"]");
    assert_eq!(parse(&de_only, &[("de", PROBE_EN)]), Err(Error::NoFallback { pack: "probe".into() }));
    let both = PROBE.replace("[\"en\"]", "[\"de\", \"en\"]");
    assert_eq!(parse(&both, &[("en", PROBE_EN)]), Err(Error::MissingText { pack: "probe".into(), code: "de".into() }));
    assert_eq!(parse(PROBE, &[("de", PROBE_EN), ("en", PROBE_EN)]), Err(Error::Unlisted { pack: "probe".into(), code: "de".into() }));
    assert_eq!(parse(PROBE, &[("en", " \n")]), Err(Error::EmptyText { pack: "probe".into(), code: "en".into() }));
}

#[test]
fn a_text_over_the_budget_is_refused() {
    let toml = "id = \"probe\"\nname = \"Probe\"\naddress = \"formal\"\nlanguages = [\"en\"]\n";
    let max = config().max_tokens;
    let fits = "a".repeat(max * 3);
    assert!(parse(toml, &[("en", &fits)]).is_ok());
    let long = "a".repeat(max * 3 + 1);
    assert_eq!(parse(toml, &[("en", &long)]), Err(Error::TooLong { pack: "probe".into(), code: "en".into(), with: String::new(), tokens: max + 1, max }));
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
