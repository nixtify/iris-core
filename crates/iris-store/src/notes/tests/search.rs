use super::*;

fn found(f: &Fixture, query: &str) -> Vec<String> {
    f.look(|r| search(r, query)).into_iter().map(|n| n.title).collect()
}

#[test]
fn finds_parts_of_words_in_title_and_text() {
    let f = fixture();
    f.note(None, "Einkauf", "Hafermilch und Käse");
    let folder = f.folder("Rezepte");
    f.note(Some(&folder), "Milchreis", "Reis, Zucker");
    f.note(None, "Zoo", "Eintritt 12 €");
    // a hit in the title comes first, although the other note is not older
    assert_eq!(found(&f, "milch"), ["Milchreis", "Einkauf"]);
    assert_eq!(found(&f, "KASE"), ["Einkauf"]);
    assert_eq!(found(&f, "reis zucker"), ["Milchreis"]);
    assert_eq!(found(&f, "  milch\nkäse "), ["Einkauf"]);
    // one word from the title, one from the text
    assert_eq!(found(&f, "einkauf hafer"), ["Einkauf"]);
    assert!(found(&f, "milch zoo").is_empty());
}

#[test]
fn the_note_changed_last_comes_first() {
    let f = fixture();
    let old = f.note(None, "a", "Milch");
    f.note(None, "b", "Milch");
    assert_eq!(found(&f, "milch"), ["b", "a"]);
    f.change(|e| note::append(e, &old, "Brot"));
    assert_eq!(found(&f, "milch"), ["a", "b"]);
}

/// Alone they would be in too many texts.
#[test]
fn short_words_alone_are_found_in_titles() {
    let f = fixture();
    f.note(None, "Ölwechsel", "TÜV");
    f.note(None, "Käse", "Öl");
    assert_eq!(found(&f, "ö"), ["Ölwechsel"]);
    assert_eq!(found(&f, "Ä"), ["Käse"]);
    assert_eq!(found(&f, "a\u{308}"), ["Käse"]);
    assert_eq!(found(&f, "öl tüv"), ["Ölwechsel"]);
}

#[test]
fn short_words_beside_a_longer_one_are_found_in_texts() {
    let f = fixture();
    f.note(None, "Termine", "Arzt am Montag um 9, 2 kg Mehl mitnehmen");
    f.note(None, "Praxis", "Kamera im Wartezimmer. Der Arzt hat montags zu, 20 Plätze, Programm mit Mehl");
    for query in ["arzt am montag", "2 kg mehl", "2 KG Mehl", "um 9 arzt", "termine 9", "mehl 2 arzt am"] {
        assert_eq!(found(&f, query), ["Termine"], "{query}");
    }
    // as it is typed there is always a hit
    for end in 4.."arzt am montag".len() {
        assert!(found(&f, &"arzt am montag"[..=end]).contains(&"Termine".to_string()), "{end}");
    }
}

#[test]
fn a_short_word_nothing_has_does_not_empty_the_search() {
    let f = fixture();
    f.note(None, "Zahnarzt", "Montag");
    f.note(None, "Termine", "Arzt, Montag");
    assert_eq!(found(&f, "arzt am montag"), ["Termine", "Zahnarzt"]);
    // the one with the longer words in the title comes first here too
    assert_eq!(found(&f, "arzt 8"), ["Zahnarzt", "Termine"]);
    // as soon as one note has it, it counts
    f.note(None, "Plan", "Arzt am Montag");
    assert_eq!(found(&f, "arzt am montag"), ["Plan"]);
    // a longer word still does
    assert!(found(&f, "arzt am dienstag").is_empty());
}

#[test]
fn sharp_s_and_double_s_are_the_same() {
    let f = fixture();
    f.note(None, "a", "Lange Straße 5");
    f.note(None, "b", "LANGE STRASSE 5");
    f.note(None, "Spaß", "");
    assert_eq!(found(&f, "straße"), ["b", "a"]);
    assert_eq!(found(&f, "Strasse"), ["b", "a"]);
    assert_eq!(found(&f, "aß"), ["Spaß", "b"]);
    assert_eq!(found(&f, "SPASS"), ["Spaß"]);
}

/// "aß" has two characters, "ass" has three: the index has only one of them.
#[test]
fn a_word_that_is_short_in_one_spelling_is_found_beside_a_longer_one() {
    let f = fixture();
    f.note(None, "Sonntag", "Er aß Kuchen, iß mit");
    f.note(None, "Montag", "Kuchen gebacken");
    for query in ["er aß kuchen", "iß kuchen", "kuchen ass", "KUCHEN ISS", "aß iß kuchen", "sonntag aß"] {
        assert_eq!(found(&f, query), ["Sonntag"], "{query}");
    }
    // like any other longer word it is not left out
    f.note(None, "Dienstag", "Torte gebacken");
    assert!(found(&f, "torte aß").is_empty());
    assert_eq!(f.look(|r| hits(r, "er aß kuchen")).left_out, Vec::<String>::new());
}

/// Some keyboards and files write "ö" as an "o" and an accent behind it.
#[test]
fn an_accent_typed_by_itself_does_not_make_a_word_longer() {
    let f = fixture();
    f.note(None, "Einkauf", "Kuchen, Öl");
    assert_eq!(found(&f, "kuchen o\u{308}l"), ["Einkauf"]);
    assert_eq!(found(&f, "kuchen öl"), ["Einkauf"]);
}

#[test]
fn a_short_word_in_the_text_ranks_behind_all_words_in_the_title() {
    let f = fixture();
    f.note(None, "Arzt am Montag", "");
    f.note(None, "Arzt, Montag", "am Vormittag");
    assert_eq!(found(&f, "arzt am montag"), ["Arzt am Montag", "Arzt, Montag"]);
}

#[test]
fn a_word_may_have_both_spellings_at_once() {
    let f = fixture();
    for text in ["Wasserstraße 5", "Schlossstraße", "Fußballpass", "Reißverschluss", "MASSSTAB", "Maßstab", "Strassenfußball"] {
        f.note(None, "x", text);
        let word = text.split(' ').next().unwrap();
        for typed in [word.to_string(), word.to_uppercase(), word.replace('ß', "ss")] {
            let hits = f.look(|r| search(r, &typed));
            assert!(hits.iter().any(|n| f.body(&n.id) == text), "{typed} for {text}");
        }
    }
    // more places than are tried in every combination: what was typed is still found
    let long = "ßassaßassaßassaß";
    f.note(None, "lang", long);
    assert_eq!(found(&f, long), ["lang"]);
}

#[test]
fn a_query_is_text_and_no_search_language() {
    let f = fixture();
    f.note(None, "a", "sagt \"nein danke\" NOT OR NEAR(x) title:b *");
    for query in ["\"nein", "NOT", "NEAR(x)", "title:b", "danke\" NOT"] {
        assert_eq!(found(&f, query), ["a"], "{query}");
    }
    for query in ["\"", "*", "b*c", "nein*", "title:sagt", "OR\"x"] {
        assert!(found(&f, query).is_empty(), "{query}");
    }
}

#[test]
fn a_query_without_a_word_is_refused() {
    let f = fixture();
    f.note(None, "a", "b");
    for query in ["", " \n", "\0", "\u{301}"] {
        assert_eq!(refusal(f.ws.try_read(|r| search(r, query))), Refusal::invalid("query"), "{query:?}");
    }
}
