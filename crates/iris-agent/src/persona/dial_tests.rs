use super::*;

/// A pack in English and German whose toml ends with `dials`.
fn pack(dials: &str) -> Result<Persona, Refused> {
    let toml = format!("id = \"probe\"\nname = \"Probe\"\naddress = \"formal\"\nlanguages = [\"de\", \"en\"]\n{dials}");
    parse(&toml, &[("de", "Du bist Probe."), ("en", "You are Probe.")])
}

/// A step with every field; `text` in both languages.
fn step(text: &str) -> String {
    format!("[[dial.step]]\nlabel = {{ de = \"Stufe\", en = \"Step\" }}\nabout = {{ de = \"Tut etwas.\", en = \"Does something.\" }}\nexample = {{ de = \"So etwa.\", en = \"Like this.\" }}\ntext = {{ de = \"{text}\", en = \"{text}\" }}\n")
}

fn dial(id: &str, steps: &[&str]) -> String {
    let steps: String = steps.iter().map(|t| step(t)).collect();
    format!("[[dial]]\nid = \"{id}\"\ndefault = 0\nlabel = {{ de = \"Regler\", en = \"Dial\" }}\n{steps}")
}

/// The one mistake of a refused pack.
fn fault(dials: &str) -> (String, Problem) {
    let found = faults(pack(dials));
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap()
}

#[test]
fn a_dial_is_read_with_its_steps_in_order() {
    let p = pack(&dial("mood", &["", "One.", "Two."]).replace("default = 0", "default = 1")).unwrap();
    let d = &p.dials()[0];
    assert_eq!((d.id(), d.default_step(), d.label("de"), d.label("fr"), d.steps().len()), ("mood", 1, "Regler", "Dial", 3));
    let s = &d.steps()[1];
    assert_eq!((s.label("de"), s.about("en"), s.example("de"), s.text("en"), s.may_decline()), ("Stufe", "Does something.", Some("So etwa."), "One.", false));
    // the example and may_decline may be left out
    let p = pack(&dial("mood", &["", "One."]).replace("example = { de = \"So etwa.\", en = \"Like this.\" }\n", "")).unwrap();
    assert_eq!(p.dials()[0].steps()[0].example("en"), None);
}

#[test]
fn a_mistake_in_a_dial_is_named_with_its_place() {
    let good = dial("mood", &["One.", "Two."]);
    assert!(pack(&good).is_ok());
    // replaces the first or the last place where `from` stands
    let first = |from: &str, to: &str| fault(&good.replacen(from, to, 1));
    let last = |from: &str, to: &str| {
        let at = good.rfind(from).unwrap();
        fault(&format!("{}{to}{}", &good[..at], &good[at + from.len()..]))
    };
    assert_eq!(first("id = \"mood\"\n", ""), ("0/id".into(), Problem::Missing));
    assert_eq!(first("\"mood\"", "\"\""), ("0/id".into(), Problem::Empty));
    for id in ["Mood", "mood2", "mood-x", "größe"] {
        assert_eq!(first("\"mood\"", &format!("\"{id}\"")), (format!("{id}/id"), Problem::Id));
    }
    let long = "a".repeat(41);
    assert_eq!(first("mood", &long), (format!("{}/id", &long[..40]), Problem::TooLong { len: 41, max: 40 }));
    assert_eq!(fault(&format!("{good}{good}")), ("mood/id".into(), Problem::Twice));
    assert_eq!(first("default = 0\n", ""), ("mood/default".into(), Problem::Missing));
    assert_eq!(first("default = 0", "default = 2"), ("mood/default".into(), Problem::Range { value: 2, min: 0, max: 1 }));
    assert_eq!(first("label = { de = \"Regler\", en = \"Dial\" }\n", ""), ("mood/label".into(), Problem::Missing));
    assert_eq!(first("de = \"Regler\", ", ""), ("mood/label/de".into(), Problem::Missing));
    assert_eq!(first("\"Regler\"", "\" \""), ("mood/label/de".into(), Problem::Empty));
    assert_eq!(last("about = { de = \"Tut etwas.\", en = \"Does something.\" }\n", ""), ("mood/1/about".into(), Problem::Missing));
    assert_eq!(last("\"Does something.\"", "\"\""), ("mood/1/about/en".into(), Problem::Empty));
    assert_eq!(last("\"Like this.\"", "\"\""), ("mood/1/example/en".into(), Problem::Empty));
    assert_eq!(last(", en = \"Two.\"", ""), ("mood/1/text/en".into(), Problem::Missing));
    assert_eq!(last("text = { de = \"Two.\", en = \"Two.\" }\n", ""), ("mood/1/text".into(), Problem::Missing));
    assert_eq!(last("en = \"Two.\"", "en = \"Two.\", fr = \"Deux.\""), ("mood/1/text/fr".into(), Problem::Unlisted));
    assert_eq!(last("\"Does something.\"", "\"Does\\nsomething.\""), ("mood/1/about/en".into(), Problem::Lines));
    assert_eq!(last("\"Two.\"", "\"Tw\\u202Eo.\""), ("mood/1/text/en".into(), Problem::Hidden { code: "U+202E".into() }));
    assert_eq!(first("default = 0", "default = -1"), ("mood/default".into(), Problem::Kind { expected: "number" }));
    // a misspelt field is no silent default
    assert_eq!(fault(&format!("{good}may_declin = true\n")), ("mood/1/may_declin".into(), Problem::Unknown));
    assert_eq!(faults(pack(&good.replacen("default", "defualt", 1))), [("mood/default".to_string(), Problem::Missing), ("mood/defualt".to_string(), Problem::Unknown)]);
}

#[test]
fn the_numbers_of_dials_and_steps_are_bounded() {
    let bounds = &config().dials;
    let ids = ["a", "b", "c", "d", "e", "f", "g"];
    let many = |n: usize| ids[..n].iter().map(|id| dial(id, &["", ""])).collect::<String>();
    assert_eq!(pack(&many(bounds.max)).unwrap().dials().len(), 6);
    assert_eq!(fault(&many(bounds.max + 1)), ("dial".into(), Problem::Range { value: 7, min: 0, max: 6 }));
    assert!(pack(&dial("mood", &[""; 5])).is_ok());
    for value in [1, 6] {
        assert_eq!(fault(&dial("mood", &vec![""; value])), ("mood/step".into(), Problem::Range { value, min: 2, max: 5 }));
    }
    assert_eq!(fault(&dial("mood", &[])), ("mood/step".into(), Problem::Missing));
}

#[test]
fn the_texts_of_the_menu_are_bounded_in_characters() {
    let good = dial("mood", &["One.", "Two."]);
    let b = &config().dials;
    for (from, max, place) in [
        ("Regler", b.max_label, "mood/label/de"),
        ("Stufe", b.max_label, "mood/0/label/de"),
        ("Tut etwas.", b.max_about, "mood/0/about/de"),
        ("So etwa.", b.max_example, "mood/0/example/de"),
    ] {
        // characters, not bytes: an umlaut is one
        assert!(pack(&good.replacen(from, &"ä".repeat(max), 1)).is_ok(), "{place}");
        assert_eq!(fault(&good.replacen(from, &"ä".repeat(max + 1), 1)), (place.into(), Problem::TooLong { len: max + 1, max }));
    }
}

/// The budget holds for the worst position of the dials, not only for the standard one, and in every language.
#[test]
fn the_longest_step_of_each_dial_counts_for_the_budget() {
    let max = config().max_tokens;
    let own = "You are Probe.".len();
    // two dials whose longest steps are not the default; each step takes a line break
    let of = |bytes: usize| {
        let half = bytes / 2;
        format!("{}{}", dial("one", &["", &"a".repeat(half), "b"]), dial("two", &["c", &"a".repeat(bytes - half)]))
    };
    let room = max * 3 - own - 2;
    assert!(pack(&of(room)).is_ok());
    let over = Problem::Budget { tokens: max + 1, max };
    assert_eq!(faults(pack(&of(room + 1))), [("text/de".to_string(), over.clone()), ("text/en".to_string(), over)]);
    // the texts of the menu cost nothing
    assert!(pack(&of(room).replace("Tut etwas.", &"ä".repeat(100))).is_ok());
    // only the English text is too long
    let english = dial("one", &["", "x"]).replace("en = \"x\"", &format!("en = \"{}\"", "a".repeat(max * 3)));
    assert!(matches!(fault(&english), (at, Problem::Budget { .. }) if at == "text/en"));
}

#[test]
fn a_character_takes_only_the_choices_its_pack_has() {
    let p = Arc::new(pack(&format!("{}{}", dial("one", &["", "One."]), dial("two", &["Two.", "Three."]))).unwrap());
    let c = Character::new(&p);
    assert_eq!(c.text("en"), "You are Probe.\nTwo.", "an empty step leaves no line");
    // the order is the pack's, whatever the order of the choices
    let c = c.with("two", 1).unwrap().with("one", 1).unwrap();
    assert_eq!(c.text("en"), "You are Probe.\nOne.\nThree.");
    assert_eq!(c.clone().with("three", 0), Err(NoSuchChoice::Dial { pack: "probe".into(), dial: "three".into() }));
    assert_eq!(c.with("one", 2), Err(NoSuchChoice::Step { pack: "probe".into(), dial: "one".into(), step: 2, last: 1 }));
}
