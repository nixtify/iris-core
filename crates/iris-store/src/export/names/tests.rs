use super::*;

/// The names for notes with these titles.
fn notes(titles: &[&str]) -> Vec<String> {
    assign(titles.iter().map(|title| (*title, ".md")), "Unbenannt")
}

fn note(title: &str) -> String {
    notes(&[title]).remove(0)
}

fn folder(name: &str) -> String {
    assign([(name, "")], "Unbenannt").remove(0)
}

#[test]
fn a_title_that_can_be_a_name_stays() {
    for title in ["Einkauf", "Äpfel & Birnen", "Notiz 1.9", "买东西", "👨‍👩‍👧 Familie", "100% #1 [neu]", "קניות"] {
        assert_eq!(note(title), format!("{title}.md"));
        assert_eq!(folder(title), title);
    }
}

#[test]
fn characters_no_system_takes_become_underscores() {
    assert_eq!(note(r#"a/b\c:d*e?f"g<h>i|j"#), "a_b_c_d_e_f_g_h_i_j.md");
    assert_eq!(note("a\0b\tc\nd\u{7f}e\u{85}f\u{2028}g\u{202e}h"), "a_b_c_d_e_f_g_h.md");
}

#[test]
fn dots_and_spaces_at_the_ends_go() {
    assert_eq!(note("  Plan ... "), "Plan.md");
    assert_eq!(folder("Plan. . ."), "Plan");
    assert_eq!(folder("z.B."), "z.B");
}

#[test]
fn no_name_is_hidden_or_leads_out() {
    for (title, name) in [("../x", "__x.md"), ("..", "Unbenannt.md"), (".", "Unbenannt.md"), ("/etc/passwd", "_etc_passwd.md"), ("Und dann... Ende", "Und dann_ Ende.md")] {
        assert_eq!(note(title), name);
    }
    assert_eq!(folder(".iris.toml"), "_iris.toml");
    assert_eq!(folder("...x"), "_x");
    assert_eq!(folder(". .x"), "_ .x");
}

#[test]
fn a_title_with_nothing_to_see_gets_the_word_for_it() {
    for title in ["", "   ", "...", "\u{200b}", "\u{3164}", " . "] {
        assert_eq!(note(title), "Unbenannt.md", "{title:?}");
    }
    assert_eq!(note("?"), "_.md");
    // the word is cleaned like a title, and if it leaves nothing either there is still a name
    assert_eq!(assign([("", ".md")], "ohne/Titel"), ["ohne_Titel.md"]);
    assert_eq!(assign([("", ""), ("", "")], ".."), ["_", "_ (2)"]);
}

#[test]
fn names_of_devices_get_an_underscore() {
    for (title, name) in [("CON", "CON_"), ("nul", "nul_"), ("Com1", "Com1_"), ("LPT³", "LPT³_"), ("NUL.txt", "NUL_.txt"), ("aux .a.b", "aux_ .a.b"), ("conin$", "conin$_")] {
        assert_eq!(folder(title), name);
        assert_eq!(note(title), format!("{name}.md"));
    }
    for title in ["CONTAINER", "COM", "COM10", "Null", "a.CON", "CON 1"] {
        assert_eq!(folder(title), title);
    }
    // also when only cutting makes one, and when the underscore needs room
    assert_eq!(folder(&format!("NUL{}x", " ".repeat(200))), "NUL_");
    let long = folder(&format!("NUL.{}", "x".repeat(200)));
    assert!(long.starts_with("NUL_.xx") && long.len() == MAX, "{long}");
}

#[test]
fn a_name_has_at_most_120_bytes() {
    assert_eq!(note(&"a".repeat(117)), format!("{}.md", "a".repeat(117)));
    assert_eq!(note(&"a".repeat(118)), format!("{}.md", "a".repeat(117)));
    // 4 bytes each: 29 of them are 116, and no half one follows
    assert_eq!(note(&"🍎".repeat(200)), format!("{}.md", "🍎".repeat(29)));
    // nothing Windows would drop is left at the cut
    assert_eq!(folder(&format!("{} . {}", "a".repeat(117), "b".repeat(9))), "a".repeat(117));
    let twice = notes(&[&"ü".repeat(200), &"ü".repeat(199)]);
    assert_eq!(twice, [format!("{}.md", "ü".repeat(58)), format!("{} (2).md", "ü".repeat(56))]);
}

#[test]
fn whoever_comes_first_keeps_the_name() {
    assert_eq!(notes(&["Notiz", "notiz", "NOTIZ", "Straße", "STRASSE"]), ["Notiz.md", "notiz (2).md", "NOTIZ (3).md", "Straße.md", "STRASSE (2).md"]);
    assert_eq!(notes(&["a/b", "a:b", "Caf\u{e9}", "Cafe\u{301}"]), ["a_b.md", "a_b (2).md", "Caf\u{e9}.md", "Cafe\u{301} (2).md"]);
    // an accent makes another name
    assert_eq!(notes(&["schon", "schön"]), ["schon.md", "schön.md"]);
}

#[test]
fn a_number_is_never_a_name_that_a_title_has_by_itself() {
    assert_eq!(notes(&["Plan", "Plan", "Plan (2)"]), ["Plan.md", "Plan (3).md", "Plan (2).md"]);
    assert_eq!(notes(&["Plan", "Plan (2)", "Plan", "plan (2)", "Plan"]), ["Plan.md", "Plan (2).md", "Plan (3).md", "plan (2) (2).md", "Plan (4).md"]);
}

#[test]
fn files_and_directories_share_their_names() {
    assert_eq!(assign([("Plan.md", ""), ("Plan", ".md"), ("Plan", "")], ""), ["Plan.md", "Plan (2).md", "Plan"]);
}

/// Whichever way a system compares names without their case, two names it takes for one have one key.
#[test]
fn a_key_is_as_coarse_as_any_comparison_without_case() {
    let lower = |text: &str| text.to_lowercase();
    let upper = |text: &str| text.to_uppercase();
    // Java compares character by character, first in upper and then in lower case
    let java = |text: &str| text.chars().map(|c| Some(c.to_uppercase()).filter(|u| u.len() == 1).map_or(c, |mut u| u.next().unwrap())).map(|c| c.to_lowercase().next().unwrap()).collect();
    let ways: [&dyn Fn(&str) -> String; 3] = [&lower, &upper, &java];
    for way in ways {
        let mut keys: BTreeMap<String, (char, String)> = BTreeMap::new();
        for c in '\0'..'\u{20000}' {
            let (first, key_of_first) = keys.entry(way(&c.to_string())).or_insert_with(|| (c, key(&c.to_string())));
            assert_eq!(key(&c.to_string()), *key_of_first, "{first:?} {c:?}");
        }
    }
}
