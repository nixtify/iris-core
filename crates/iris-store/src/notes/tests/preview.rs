use super::*;
use crate::notes::preview::{preview, READ};

/// The preview of a note called "Einkauf".
fn line(body: &str) -> String {
    let f = fixture();
    f.note(None, "Einkauf", body);
    f.look(|r| contents(r, None, Sort::default())).notes.remove(0).preview
}

#[test]
fn the_first_line_with_something_to_see() {
    for (body, expected) in [
        ("Milch\nBrot", "Milch"),
        ("\r\n \t\r\n  Milch  und\t Käse \r\nBrot", "Milch und Käse"),
        ("\rMilch\rBrot", "Milch"),
        ("---\n* * *\n___\n===\nMilch", "Milch"),
        ("\u{200b}\n#\n-\n- [ ]\n>\n![](bild.png)\nMilch", "Milch"),
        ("", ""),
        ("\n \n\r\n\u{feff}\n", ""),
        ("---", ""),
        ("--", "--"),
    ] {
        assert_eq!(line(body), expected, "{body:?}");
    }
}

#[test]
fn a_line_that_repeats_the_title_is_passed_over() {
    for body in ["# Einkauf\nMilch", "## **einkauf** ##\n\nMilch", "Einkauf\n===\nMilch", "Einkauf\r\n---\r\nMilch", "> # Einkauf\n> Milch", "Einkauf\nMilch", "Einkauf\n\n---\nMilch", "- einkauf\nMilch"] {
        assert_eq!(line(body), "Milch", "{body:?}");
    }
    assert_eq!([line("# Einkauf"), line("Einkauf")], ["", ""]);
    // called by its first line as it stands there
    assert_eq!(preview("# Einkauf", "# Einkauf\nMilch"), "Milch");
    assert_eq!(line("# Einkauf am Samstag\nMilch"), "Einkauf am Samstag");
}

#[test]
fn code_is_shown_as_it_is() {
    for (body, expected) in [
        ("```rust\n# let *a* = 1;\n```", "# let *a* = 1;"),
        ("~~~\n\n---\n~~~", "---"),
        ("````\n```\n````", "```"),
        ("```\n```\nMilch", "Milch"),
        ("```\n\n```", ""),
        ("```", ""),
        ("> ```\n> x_1\n> ```", "x_1"),
        ("```x``` und mehr", "x und mehr"),
    ] {
        assert_eq!(line(body), expected, "{body:?}");
    }
}

#[test]
fn a_line_is_shown_without_what_formats_it() {
    for (body, expected) in [
        ("### Woche 3 ###", "Woche 3"),
        ("# C#", "C#"),
        ("#Schule und mehr", "#Schule und mehr"),
        ("> > Zitat", "Zitat"),
        ("- Milch", "Milch"),
        ("* Milch", "Milch"),
        ("+ Milch", "Milch"),
        ("- [ ] Milch", "Milch"),
        ("  - [x] Milch", "Milch"),
        ("1. [X] **Milch**", "Milch"),
        ("- # Milch", "Milch"),
        ("[ ] Milch", "[ ] Milch"),
        ("-5 Grad", "-5 Grad"),
        ("1.5 Liter", "1.5 Liter"),
        ("**Milch** und *Käse*, __Brot__, _Eier_, ~~Mehl~~, `Salz`", "Milch und Käse, Brot, Eier, Mehl, Salz"),
        ("***Milch*** **und *Käse***", "Milch und Käse"),
        ("Hafer**milch**", "Hafermilch"),
        ("2 * 3 = 6 * 1", "2 * 3 = 6 * 1"),
        ("datei_name und a__b__c", "datei_name und a__b__c"),
        ("a ~ b, ~5 Minuten~", "a ~ b, ~5 Minuten~"),
        ("**offen und *zu*", "**offen und zu"),
        ("*Milch _und* Käse_", "Milch _und Käse_"),
        ("*Milch _und ~~Käse* Brot_", "Milch _und ~~Käse Brot_"),
        ("f*(x)* und *(x)*f, *(x)*", "f*(x)* und *(x)*f, (x)"),
        ("`` a`b `` und `*x*` und ein `", "a`b und *x* und ein `"),
        (r"\*kein\* \# C:\Daten", r"*kein* # C:\Daten"),
    ] {
        assert_eq!(line(body), expected, "{body:?}");
    }
}

/// "1. Mai" looks like the beginning of a list, so a number goes only where something else says that it is one.
#[test]
fn a_number_goes_when_a_list_begins_with_it() {
    for (body, expected) in [
        ("1. Milch\n2. Brot", "Milch"),
        ("0) Milch\r\n\r\n1) Brot", "Milch"),
        // Markdown counts by itself
        ("1. Milch\n1. Brot", "Milch"),
        ("> 1. Milch\n> 2. Brot", "Milch"),
        ("# Einkauf\n  1. **Milch**\n  2. Brot", "Milch"),
        ("1. [ ] Milch", "Milch"),
        ("1. Mai Demo", "1. Mai Demo"),
        ("1. Mai Demo\nTreffpunkt am Bahnhof", "1. Mai Demo"),
        ("1. Mai Demo\n15. Mai Schulfest", "1. Mai Demo"),
        ("1. FC Köln\n2) Tickets", "1. FC Köln"),
        ("1. FC Köln\n2.Liga", "1. FC Köln"),
        ("0. Stunde fällt aus", "0. Stunde fällt aus"),
        ("24. Dezember: Bescherung\n25. Dezember: Oma", "24. Dezember: Bescherung"),
        ("4294967295. x\n4294967296. y", "4294967295. x"),
        ("1.\n2.\nMilch", "Milch"),
    ] {
        assert_eq!(line(body), expected, "{body:?}");
    }
}

#[test]
fn a_link_is_its_text() {
    for (body, expected) in [
        ("[Rezept](https://example.org/a_b_c) lesen", "Rezept lesen"),
        ("[**Rezept** [2]](<a b> \"Titel\")", "Rezept [2]"),
        ("[Wiki](https://example.org/Reis_(Pflanze)) lesen", "Wiki lesen"),
        ("![Foto](bild.png 'am See')", "Foto"),
        ("[![Logo](logo.png)](https://example.org)", "Logo"),
        ("<https://example.org> und a < b > c", "https://example.org und a < b > c"),
        ("[Punkt 1] (siehe unten)", "[Punkt 1] (siehe unten)"),
        ("[Punkt 1](siehe unten)", "[Punkt 1](siehe unten)"),
        ("Liste [a, b] und ] und [", "Liste [a, b] und ] und ["),
        ("Hallo ![", "Hallo !["),
    ] {
        assert_eq!(line(body), expected, "{body:?}");
    }
    // a picture that is written into the text goes on behind what is read
    assert_eq!(line(&format!("![Foto](data:image/png;base64,{})\nMilch", "iVBO".repeat(2_000))), "Foto");
}

#[test]
fn a_preview_has_an_end() {
    assert_eq!(line(&"ü".repeat(500)), "ü".repeat(160));
    // no half picture at the cut
    let family = "👨\u{200d}👩\u{200d}👧";
    assert_eq!(line(&format!("{}{family}{family}", "a".repeat(156))), "a".repeat(156));
    assert_eq!(line(&format!("{}{family}{family}", "a".repeat(155))), format!("{}{family}", "a".repeat(155)));
    assert_eq!(line(&format!("{} Milch", "a".repeat(159))), "a".repeat(159));
    // only the beginning of a text is read
    assert_eq!(line(&format!("{}Milch", "\n".repeat(READ - 5))), "Milch");
    assert_eq!(line(&format!("{}Milch", "\n".repeat(READ - 2))), "Mi");
    assert_eq!(line(&format!("{}Milch", "\n".repeat(READ))), "");
}

/// No text makes it fail or run on, and what comes out is one line.
#[test]
fn any_text_has_a_preview() {
    let signs = ["*", "**", "_", "~~", "`", "```", "[", "](", ")", "![", "<", ">", "#", "-", "1.", "\\", " ", "\n", "\r", "a", "ß", "👩\u{200d}", "\u{301}", "\0", "://"];
    let mut dice: u64 = 5;
    for _ in 0..5_000 {
        let mut text = String::new();
        for _ in 0..40 {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            text += signs[(dice >> 33) as usize % signs.len()];
        }
        let line = preview("a", &text);
        assert!(line.chars().count() <= 160 && !line.contains(char::is_control) && line == line.trim(), "{text:?} {line:?}");
    }
    for sign in signs {
        preview("a", &sign.repeat(READ));
    }
}
