use super::*;
use crate::excerpt::Piece;
use crate::tags::{self, Owner};

/// The pieces as a line, with brackets around what was found.
fn line(pieces: &[Piece]) -> String {
    pieces.iter().map(|piece| if piece.hit { format!("[{}]", piece.text) } else { piece.text.clone() }).collect()
}

/// Title and excerpt of each hit.
fn shown(f: &Fixture, query: &str) -> Vec<(String, String)> {
    f.look(|r| hits(r, query)).first.iter().map(|hit| (line(&hit.title), line(&hit.found))).collect()
}

fn pair(title: &str, found: &str) -> (String, String) {
    (title.into(), found.into())
}

#[test]
fn a_hit_shows_where_the_words_are() {
    let f = fixture();
    f.note(None, "Einkauf", "Hafermilch\nund Käse");
    f.note(None, "Milchreis", "mit Milch");
    // all in the title: nothing else to show
    assert_eq!(shown(&f, "milch"), [pair("[Milch]reis", ""), pair("Einkauf", "Hafer[milch] und Käse")]);
    assert_eq!(shown(&f, "kase einkauf"), [pair("[Einkauf]", "Hafermilch und [Käse]")]);
    assert_eq!(shown(&f, "käse hafer"), [pair("Einkauf", "[Hafer]milch und [Käse]")]);
    assert_eq!(f.look(|r| hits(r, "zoo")), crate::search::Hits { first: Vec::new(), total: 0, left_out: Vec::new() });
    assert_eq!(refusal(f.ws.try_read(|r| hits(r, " "))), Refusal::invalid("query"));
}

#[test]
fn the_excerpt_is_around_the_first_word_that_is_not_in_the_title() {
    let f = fixture();
    let between = "und so weiter ".repeat(30);
    f.note(None, "Milch", &format!("Milch {between} Brot {between} Käse"));
    let found = &shown(&f, "milch käse brot")[0].1;
    assert!(found.starts_with("…") && found.ends_with("[Käse]") && !found.contains("[Brot]"), "{found}");
    let found = &shown(&f, "brot käse")[0].1;
    assert!(found.contains("[Brot]") && !found.contains("[Käse]"), "{found}");
}

#[test]
fn both_spellings_are_marked() {
    let f = fixture();
    f.note(None, "Straße", "");
    f.note(None, "Abholen", "in der Wasserstraße 5");
    assert_eq!(shown(&f, "strasse"), [pair("[Straße]", ""), pair("Abholen", "in der Wasser[straße] 5")]);
    assert_eq!(shown(&f, "WASSERSTRASSE"), [pair("Abholen", "in der [Wasserstraße] 5")]);
}

#[test]
fn short_words_are_marked_where_they_count() {
    let f = fixture();
    f.note(None, "Ölwechsel", "Öl beim TÜV");
    assert_eq!(shown(&f, "ö"), [pair("[Ö]lwechsel", "")]);
    assert_eq!(shown(&f, "öl"), [pair("[Öl]wechsel", "")]);
    assert_eq!(shown(&f, "öl tüv"), [pair("[Öl]wechsel", "[Öl] beim [TÜV]")]);
    // the line is around the longer word, and "am" within a word is no hit
    f.note(None, "Termine", "Kamera abholen am Samstag, zum Arzt am Montag");
    assert_eq!(shown(&f, "am arzt"), [pair("Termine", "Kamera abholen [am] Samstag, zum [Arzt] [am] Montag")]);
    assert_eq!(shown(&f, "termine am"), [pair("[Termine]", "Kamera abholen [am] Samstag, zum Arzt [am] Montag")]);
}

#[test]
fn a_search_without_the_short_words_says_so_and_marks_none() {
    let f = fixture();
    f.note(None, "Termine am See", "Arzt am Montag um 9");
    let found = |query: &str| f.look(|r| hits(r, query));
    assert_eq!((found("arzt am montag").total, found("arzt am montag").left_out), (1, Vec::new()));
    assert_eq!((found("arzt Ab montag 8").total, found("arzt Ab montag 8").left_out), (1, vec!["Ab".to_string(), "8".into()]));
    // one of them is missing, so none counted
    assert_eq!(shown(&f, "arzt am 8"), [pair("Termine am See", "[Arzt] am Montag um 9")]);
    // nothing was found without them either
    assert_eq!(found("zahnarzt am"), crate::search::Hits { first: Vec::new(), total: 0, left_out: Vec::new() });
    assert_eq!(found("ab"), crate::search::Hits { first: Vec::new(), total: 0, left_out: Vec::new() });
}

#[test]
fn a_hit_says_in_which_folder_it_is() {
    let f = fixture();
    let folder = f.folder("Schule/Mathe");
    f.note(Some(&folder), "Milch", "");
    f.note(None, "Milch", "");
    let paths: Vec<Vec<String>> = f.look(|r| hits(r, "milch")).first.into_iter().map(|hit| hit.path).collect();
    assert_eq!(paths, [vec![], vec!["Schule", "Mathe"]]);
}

#[test]
fn only_the_first_hits_are_shown_in_the_order_of_the_search() {
    let f = fixture();
    f.change(|e| (0..60).try_for_each(|n| note::create(e, None, &format!("Notiz {n}"), "Milch").map(drop)));
    f.note(None, "Milch", "");
    let hits = f.look(|r| hits(r, "milch"));
    assert_eq!((hits.first.len(), hits.total), (50, 61));
    let all = f.look(|r| search(r, "milch"));
    assert!(hits.first.iter().map(|hit| &hit.row).eq(&all[..50]));
}

#[test]
fn a_tag_narrows_a_search_down() {
    let f = fixture();
    let cake = f.note(None, "Kuchen", "mit Äpfeln");
    f.note(None, "Apfelbaum", "");
    f.change(|e| tags::add(e, Owner::Note, &cake, "Rezept"));
    let with = |query: &str, tag: &str| f.ws.try_read(|r| hits_tagged(r, query, tag));
    let found = with("apfel", "rezept").unwrap();
    assert_eq!((found.total, line(&found.first[0].title), line(&found.first[0].found)), (1, "Kuchen".into(), "mit [Äpfel]n".into()));
    assert_eq!(with("baum", "Rezept").unwrap().total, 0);
    assert_eq!(refusal(with("apfel", "Rezpt")), Refusal::not_found("tag", "Rezpt"));
}

/// Soft hyphens from a web page, and the joiners that make one picture of three.
#[test]
fn characters_nobody_sees_hide_no_word() {
    let f = fixture();
    let family = "👨\u{200d}👩\u{200d}👧";
    f.note(None, "Reise", &format!("{family} mit dem Donau\u{ad}dampf\u{200b}schiff {family}"));
    for query in ["donaudampfschiff", "DONAUDAMPF\u{ad}SCHIFF"] {
        assert_eq!(shown(&f, query), [pair("Reise", &format!("{family} mit dem [Donau\u{ad}dampf\u{200b}schiff] {family}"))]);
    }
    assert_eq!(f.look(|r| contents(r, None, Sort::default())).notes[0].preview, f.body(&f.look(|r| search(r, "reise"))[0].id));
}

/// An emoji may have a character that says how it is drawn. The index keeps that one, so a query must too.
#[test]
fn emoji_of_several_characters_are_found() {
    for (body, query) in [
        ("Grillen ❤\u{fe0f}\u{200d}🔥 heute", "❤\u{fe0f}\u{200d}🔥"),
        ("Fest 🏳\u{fe0f}\u{200d}🌈 Samstag", "🏳\u{fe0f}\u{200d}🌈"),
        ("Plan 1\u{fe0f}\u{20e3}2\u{fe0f}\u{20e3}3\u{fe0f}\u{20e3} los", "1\u{fe0f}\u{20e3}2\u{fe0f}\u{20e3}3\u{fe0f}\u{20e3}"),
        ("Schritt 1\u{fe0f}\u{20e3} zuerst", "1\u{fe0f}\u{20e3}"),
        ("☀\u{fe0f}Urlaub planen", "☀\u{fe0f}Urlaub"),
        ("⚠\u{fe0f}⚠\u{fe0f} Ofen", "⚠\u{fe0f}⚠\u{fe0f}"),
        ("🕵\u{fe0f}\u{200d}♂\u{fe0f} Krimi", "🕵\u{fe0f}\u{200d}♂\u{fe0f}"),
        ("Idee ❤\u{fe0f}💡 gut", "❤\u{fe0f}💡"),
    ] {
        let f = fixture();
        f.note(None, "Notiz", body);
        assert_eq!(shown(&f, query), [pair("Notiz", &body.replace(query, &format!("[{query}]")))], "{query}");
    }
}
