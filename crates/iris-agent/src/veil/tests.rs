//! What is hidden, that it comes back letter by letter, and what the stream shows. Invented names and numbers.

use super::*;
use crate::provider::FunctionCall;
use serde_json::json;

fn privacy(contacts: &[&str], places: &[&str]) -> Privacy {
    let own = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
    Privacy { contacts: own(contacts), places: own(places) }
}

fn veil(contacts: &[&str], places: &[&str]) -> Veil {
    Veil::new(&privacy(contacts, places), "de")
}

/// `text` hidden by a new veil, after a check that showing it again gives `text`.
fn hidden(contacts: &[&str], places: &[&str], text: &str) -> String {
    let mut veil = veil(contacts, places);
    let hidden = veil.hide(text);
    assert_eq!(veil.reader().show(&hidden), text, "hidden as {hidden}");
    hidden
}

#[test]
fn names_and_their_parts_are_hidden_longest_first_and_at_word_ends() {
    let names = |text| hidden(&["Anna Müller", "Anna-Lena Groß"], &["Musterstadt"], text);
    assert_eq!(names("Anna Müller trifft Anna in Musterstadt"), "[Kontakt 1] trifft [Kontakt 2] in [Ort 1]");
    assert_eq!(names("Anna-Lena Groß, Lena"), "[Kontakt 1], [Kontakt 2]");
    assert_eq!(names("Annas Geschenk, Anna's Buch, ANNAS Tee"), "[Kontakt 1]s Geschenk, [Kontakt 1]'s Buch, [Kontakt 2]S Tee");
    assert_eq!(names("Annabell, Hanna, Savanna und Annasee"), "Annabell, Hanna, Savanna und Annasee");
    assert_eq!(hidden(&["Andrea", "Andreas", "Annas Laden", "Anna"], &[], "Andreas, Andreas' Rad, Annas Laden"), "[Kontakt 1], [Kontakt 1]' Rad, [Kontakt 2]");
    assert_eq!(names("(Anna) *Müller* _Lena_ „Groß“"), "([Kontakt 1]) *[Kontakt 2]* _[Kontakt 3]_ „[Kontakt 4]“");
}

#[test]
fn the_same_text_keeps_its_placeholder_and_each_spelling_has_its_own() {
    let mut v = veil(&["Anna", "Will"], &[]);
    assert_eq!(v.hide("Anna und anna und Anna"), "[Kontakt 1] und [Kontakt 2] und [Kontakt 1]");
    assert_eq!(v.hide("anna"), "[Kontakt 2]");
    // "will" is no contact here: it must not come back as "Will"
    let wish = v.hide("ich will Milch");
    assert_eq!(v.reader().show(&wish), "ich will Milch");
}

#[test]
fn a_name_is_found_in_another_spelling() {
    let contacts = ["Sean O'Neil", "Jörg Groß", "Aenne Mueller", "René Weiss", "Zoë"];
    for (text, shown) in [
        // the apostrophe a keyboard sets by itself, and the others
        ("O'Neil, O’Neil, o‘neil, O´Neils", "[Kontakt 1], [Kontakt 2], [Kontakt 3], [Kontakt 4]s"),
        ("Sean O’Neil", "[Kontakt 1]"),
        ("Gross, GROSS, Groß, GROẞ und Joerg", "[Kontakt 1], [Kontakt 2], [Kontakt 3], [Kontakt 4] und [Kontakt 5]"),
        ("Müller, MÜLLER, Mueller, Änne", "[Kontakt 1], [Kontakt 2], [Kontakt 3], [Kontakt 4]"),
        // an accent stored as a character of its own
        ("Mu\u{308}ller, Rene\u{301}s, Zoe\u{308}", "[Kontakt 1], [Kontakt 2]s, [Kontakt 3]"),
        // several words are a name also in small letters
        ("jörg gross, joerg gross, rené weiß", "[Kontakt 1], [Kontakt 2], [Kontakt 3]"),
        ("Weiß kommt", "[Kontakt 1] kommt"),
    ] {
        assert_eq!(hidden(&contacts, &[], text), shown, "{text}");
    }
    assert_eq!(hidden(&["Jo\u{308}rg"], &["Köln-Süd"], "Jörg in Koeln Süd"), "[Kontakt 1] in [Ort 1] [Ort 2]");
}

#[test]
fn another_spelling_does_not_make_a_name_of_an_ordinary_word() {
    let contacts = ["Ina Weiss", "Tim Gross", "Kai Schoen", "Lea Gruen", "Notruf Fuer Kinder", "Udo Masse"];
    for text in ["ich weiß es, das ist groß und schön grün", "Für mich, für dich, in Maßen, weißt du", "Weise Großes Grüne", "Mussen", "das maß er"] {
        assert_eq!(hidden(&contacts, &[], text), text);
    }
    // a letter without its dots or accent is another letter, and half of an ß is none
    for text in ["Muller", "Rene", "Zoe", "Zoee", "Gros", "Groses", "Grosse"] {
        assert_eq!(hidden(&["Eva Müller", "René", "Zoë", "Jörg Groß"], &[], text), text);
    }
    assert_eq!(hidden(&["Jens Gros", "Mu", "Ann"], &[], "Groß, Mu\u{308}ller, Ann\u{e9}"), "Groß, Mu\u{308}ller, Ann\u{e9}");
}

#[test]
fn small_words_and_what_has_no_letter_are_no_names() {
    let text = "Das ist der Plan von 2026, a b 1 und die Frau";
    assert_eq!(hidden(&["Ada von der Heide", "Frau Beispiel", "Abi 2026", "B", "", " ", "1"], &["Bad Musterstadt"], text), text);
    assert_eq!(hidden(&["Ada von der Heide", "Jo"], &[], "Heide und Jo"), "[Kontakt 1] und [Kontakt 2]");
}

#[test]
fn a_contact_goes_before_a_place_of_the_same_name_and_the_longer_name_before_both() {
    assert_eq!(hidden(&["Paris"], &["Paris", "Paris Nord"], "Paris, Paris Nord"), "[Kontakt 1], [Ort 1]");
}

#[test]
fn numbers_are_hidden_and_dates_times_and_amounts_are_not() {
    for number in ["0176 1234567", "+49 176 1234567", "030/1234567", "0176-12-34567", "030-12-3456", "0176-12-12-26", "a.b+c@mail.example.com", "DE12 3456 7890 1234 5678 90", "DE12345678901234567890", "20261223"] {
        assert_eq!(hidden(&[], &[], number), "[Nummer 1]", "{number}");
        assert_eq!(hidden(&[], &[], &format!("Tel:{number}, um 18:30 Uhr")), "Tel:[Nummer 1], um 18:30 Uhr", "{number}");
        assert_eq!(hidden(&[], &[], &format!("Am 2026-12-23 {number} bis 18:30")), "Am 2026-12-23 [Nummer 1] bis 18:30", "{number}");
        assert_eq!(hidden(&[], &[], &format!("Um 18:30 {number} anrufen")), "Um 18:30 [Nummer 1] anrufen", "{number}");
    }
    assert_eq!(hidden(&[], &[], "(030) 1234567"), "([Nummer 1]");
    for text in ["2026-12-23", "2026-12-23T16:30:00", "23.12.2026", "23/12/2026", "23-12-26", "2026-12-23 16:00", "2026-12-23 2026-12-25", "2026-12-23 - 2026-12-25", "16:00-17:30", "112", "110 oder 112", "1 2 3 4 5 6", "1.234.567,89 €", "300 g, 2,5 kg", "Raum 204 / 205"] {
        assert_eq!(hidden(&[], &[], text), text);
    }
    assert_eq!(hidden(&[], &[], "18:00 0176 1234567 19:00"), "18:00 [Nummer 1] 19:00");
}

#[test]
fn a_name_does_not_reach_into_a_number_and_a_number_not_into_a_name() {
    assert_eq!(hidden(&["Anna 0176 1234567", "example"], &[], "Anna 0176 1234567, anna@example.org"), "[Kontakt 1] [Nummer 1], [Nummer 2]");
}

#[test]
fn a_contact_written_with_its_last_digits_comes_back_character_by_character() {
    // as the phone names two contacts that only the last four or nine digits tell apart
    let forms = [
        (["Dr. Beispiel (Mobil, ...1234)", "Dr. Beispiel (Mobil, ...5678)"], ["[Kontakt 1] (Mobil, ...1234)", "[Kontakt 1] (Mobil, ...5678)"]),
        (["Sam (...1234)", "Sam (...5678)"], ["[Kontakt 1] (...1234)", "[Kontakt 1] (...5678)"]),
        (["Sam (...305550001)", "Sam (...405550001)"], ["[Kontakt 1] (...[Nummer 1])", "[Kontakt 1] (...[Nummer 2])"]),
        (["Sam (Mobil, ...305550001)", "Sam (Mobil, ...405550001)"], ["[Kontakt 1] (Mobil, ...[Nummer 1])", "[Kontakt 1] (Mobil, ...[Nummer 2])"]),
    ];
    for (clear, shown) in forms {
        let mut v = veil(&["Dr. Beispiel", "Sam"], &[]);
        let result = json!({"ok": false, "error": "ambiguous", "choices": clear}).to_string();
        let read: Value = serde_json::from_str(&v.hide_json(&result)).unwrap();
        assert_eq!(read["choices"], json!(shown));
        for (clear, shown) in clear.iter().zip(shown) {
            let chosen = Reply { text: None, tool_calls: vec![call("a", "call_start", &json!({"contact": shown}).to_string())], truncated: false, usage: None };
            let arguments = v.reader().reply(chosen).tool_calls[0].function.arguments.clone();
            assert_eq!(serde_json::from_str::<Value>(&arguments).unwrap(), json!({"contact": clear}));
            assert!(!v.unresolved(&arguments));
        }
    }
}

#[test]
fn whatever_the_text_it_comes_back_unchanged() {
    // every pair of awkward pieces beside each other
    let pieces = ["Anna", "anna", "ANNAS", "s", " ", "-", "ß", "İ", "é", "e\u{301}", "🍵", "[", "]", "+", "(", "0176 1234567", "2026-12-23", "\u{308}", "’", "ẞ", ":", "18:30", "\n", "a@b.example", "DE12345678901234567890", "\u{0}", "\"", "\\"];
    for a in pieces {
        for b in pieces {
            for c in pieces {
                hidden(&["Anna Groß", "İda", "é", "🍵 Tee", "ßa", "s’s", "ü", "Annass"], &["Anna"], &format!("{a}{b}{c}"));
            }
        }
    }
}

fn call(id: &str, function: &str, arguments: &str) -> ToolCall {
    ToolCall { id: id.into(), kind: "function".into(), function: FunctionCall { name: function.into(), arguments: arguments.into() } }
}

#[test]
fn results_of_plain_modules_go_out_as_they_are_and_ids_count_within_one_reply() {
    let result = |id: &str| Message::Tool { tool_call_id: id.into(), content: r#"{"Anna":"Anna","n":[1,"Anna"]}"#.into() };
    let round = |function: &str| [Message::Assistant { content: None, tool_calls: vec![call("c0", function, r#"{"a": "x"}"#)] }, result("c0")];
    let messages = [round("note_tree"), round("calendar_show"), round("note_tree"), round("load_module"), round("made_up")].concat();
    let out = veil(&["Anna"], &[]).outgoing(&messages);
    let contents: Vec<bool> = out.iter().filter_map(|m| match m {
        Message::Tool { content, .. } => Some(content == r#"{"Anna":"[Kontakt 1]","n":[1,"[Kontakt 1]"]}"#),
        _ => None,
    }).collect();
    assert_eq!(contents, [true, false, true, false, true]);
    assert_eq!(out[3], messages[3], "the calendar's result, unchanged");
    assert_eq!(out[0], messages[0], "arguments with nothing to hide keep their form");
}

#[test]
fn the_plain_modules_are_the_ones_the_user_named() {
    let mut plain: Vec<&str> = modules::all().iter().filter(|m| m.plain_results).map(|m| m.id.as_str()).collect();
    plain.sort_unstable();
    assert_eq!(plain, ["calendar", "day", "list", "reminder", "school", "task"]);
}

#[test]
fn a_reply_comes_back_in_clear_text_also_inside_json() {
    let mut v = veil(&["Anna \"Anni\" Groß"], &[]);
    let name = v.hide("Anna \"Anni\" Groß");
    assert_eq!(name, "[Kontakt 1]");
    let arguments = json!({"[Kontakt 1]": 1, "text": "Für [Kontakt 1]", "items": [{"to": "[Kontakt 1]"}]}).to_string();
    let reply = Reply { text: Some("[Kontakt 1] und [Kontakt 7]".into()), tool_calls: vec![call("a", "note_create", &arguments), call("b", "note_create", "{\"text\": [Kontakt 1]")], truncated: true, usage: None };
    let shown = v.reader().reply(reply);
    assert_eq!(shown.text.as_deref(), Some("Anna \"Anni\" Groß und [Kontakt 7]"));
    let read: Value = serde_json::from_str(&shown.tool_calls[0].function.arguments).unwrap();
    assert_eq!(read, json!({"[Kontakt 1]": 1, "text": "Für Anna \"Anni\" Groß", "items": [{"to": "Anna \"Anni\" Groß"}]}));
    assert_eq!(shown.tool_calls[1].function.arguments, "{\"text\": [Kontakt 1]");
    assert!(shown.truncated);
}

#[test]
fn a_placeholder_nobody_handed_out_is_found_in_arguments_also_when_it_is_misspelt() {
    let v = veil(&["Anna"], &[]);
    for text in ["[Kontakt 1]", "für [kontakt 12]", "[ Ort 3 ]", "[Nummer1]", "\\u005bKontakt 1]", "[Contact 1]", "[Place 2]", "[number 3]"] {
        assert!(v.unresolved(&format!(r#"{{"a":[{{"b":"{text}"}}]}}"#)), "{text}");
    }
    for text in ["[ ] Milch", "[Kontakt]", "Kontakt 1", "[Ort A]", "[1]"] {
        assert!(!v.unresolved(&json!({"text": text}).to_string()), "{text}");
    }
    for text in ["[Contact 1]", "[Kontakt 1]"] {
        assert!(Veil::new(&Privacy::default(), "en").unresolved(&json!({"a": text}).to_string()), "{text}");
    }
}

/// What the stream shows while `text` arrives character by character.
fn streamed(v: &Veil, text: &str) -> Vec<String> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let to = seen.clone();
    let sink = v.reader().sink(Arc::new(move |t: &str| to.lock().unwrap().push(t.to_string())));
    for (i, c) in text.char_indices() {
        sink(text[..i + c.len_utf8()].trim());
    }
    let seen = seen.lock().unwrap().clone();
    seen
}

#[test]
fn the_stream_never_shows_a_placeholder_nor_the_beginning_of_one() {
    let mut v = veil(&["Anna"], &["Musterstadt"]);
    v.hide("Anna Musterstadt 0176 1234567");
    let seen = streamed(&v, "Ruf [Kontakt 1] in [Ort 1] an: [Nummer 1].");
    assert_eq!(seen.last().unwrap(), "Ruf Anna in Musterstadt an: 0176 1234567.");
    assert!(seen.iter().all(|t| !t.contains('[')), "{seen:?}");
    assert!(seen.windows(2).all(|w| w[1].starts_with(&w[0]) && w[0] != w[1]), "it only grows: {seen:?}");
}

#[test]
fn a_bracket_that_becomes_no_placeholder_is_shown_as_soon_as_that_is_clear() {
    let v = veil(&["Anna"], &[]);
    let seen = streamed(&v, "Liste: [x] Milch [Kontaktlinsen]");
    assert_eq!(seen.last().unwrap(), "Liste: [x] Milch [Kontaktlinsen]");
    assert!(seen.contains(&"Liste: [x".to_string()));
    assert!(!seen.contains(&"Liste: [".to_string()));
    assert!(seen.contains(&"Liste: [x] Milch [Kontaktl".to_string()));
}

#[test]
fn every_language_has_its_words_and_a_rule_that_names_them() {
    for code in ["de", "en"] {
        let l = language(code);
        for kind in [Kind::Contact, Kind::Place, Kind::Number] {
            let example = format!("[{} 1]", l.word(kind));
            assert!(l.words.rule.contains(&example), "{code}: {example}");
            assert!(l.like.is_match(&example));
        }
        assert!(l.words.small.iter().all(|w| *w == w.to_lowercase()), "{code}: small words are compared in small letters");
    }
    assert!(std::ptr::eq(language("fr"), language("en")));
}

#[test]
fn a_misspelt_field_is_an_error_and_a_missing_list_is_empty() {
    assert!(serde_json::from_value::<Privacy>(json!({"contact": ["Anna"]})).is_err());
    assert_eq!(serde_json::from_value::<Privacy>(json!({"places": ["Musterstadt"]})).unwrap(), privacy(&[], &["Musterstadt"]));
}

#[test]
fn thousands_of_contacts_and_a_long_conversation_take_no_noticeable_time() {
    let contacts: Vec<String> = (0..5000).map(|i| format!("Vorname{i} Nachname{i}")).collect();
    let text = "Heute treffe ich Vorname17 und dann Nachname4999 im Park, danach kaufen wir ein. ".repeat(1500);
    let started = std::time::Instant::now();
    let mut v = Veil::new(&Privacy { contacts, places: Vec::new() }, "de");
    let hidden = v.hide(&text);
    assert!(!hidden.contains("name17") && !hidden.contains("name4999"));
    // a debug build on a busy machine; a release build is far below
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}
