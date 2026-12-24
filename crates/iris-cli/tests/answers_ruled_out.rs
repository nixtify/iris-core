//! "Nicht die erste" after a question of the app must never be taken for "die erste": the phone would call that number.

use iris_cli::Session;

/// Language, what was asked for (`expect` and `slot`), an answer, and answers that rule something out.
const RULED_OUT: &[(&str, &str, &str, &str, &[&str])] = &[
    ("de", "choice", "", "Die erste", &["Nicht die erste", "Die erste nicht", "Nein, nicht die erste", "Nicht Mobil", "Nicht Mobil, sondern Arbeit", "Keine", "Alle außer der ersten"]),
    ("en", "choice", "", "The first one", &["Not the first one", "No, not the first one", "Not mobile", "Neither", "Anyone except the first one"]),
    ("de", "slot", "person", "Ben", &["Nicht Ben", "Ben nicht", "Auf keinen Fall Ben", "Ruf Ben nicht an", "Niemanden"]),
    ("en", "slot", "person", "Ben", &["Not Ben", "Don't call Ben", "Nobody"]),
    ("de", "slot", "place", "Nach Köln", &["Nicht nach Köln", "Nein, nicht nach Köln"]),
    ("en", "slot", "place", "To Cologne", &["Not to Cologne"]),
    ("de", "slot", "date", "Morgen", &["Nicht morgen", "Morgen nicht"]),
    ("de", "slot", "time", "Um 7", &["Nicht um 7"]),
    ("en", "slot", "time", "At 7", &["Not at 7"]),
    ("de", "slot", "duration", "Fünf Minuten", &["Keine fünf Minuten"]),
    ("de", "slot", "app", "Kalender", &["Nicht den Kalender"]),
    ("de", "confirm", "", "Ja, mach das", &["Ja, aber nicht jetzt"]),
];

/// What has a "not" that rules nothing out, or none at all.
const MEANT: &[(&str, &str, &str, &str)] = &[
    ("de", "slot", "title", "Müll nicht vergessen"),
    ("de", "slot", "title", "Anna mag keine Nüsse"),
    ("en", "slot", "text", "I can not come"),
    ("de", "slot", "time", "Um 7, vergiss das nicht"),
    ("de", "slot", "time", "Nicht später als 7"),
    ("de", "choice", "", "Nein, die zweite"),
    ("de", "confirm", "", "Nein"),
    // no question is open, or nobody said in which language
    ("de", "", "", "Nicht die erste"),
    ("", "choice", "", "Nicht die erste"),
];

#[test]
fn an_answer_that_names_what_is_not_meant_is_told_from_one_that_is() {
    let session = Session::new(1_794_322_800_000, "Europe/Berlin", "de");
    let ruled_out = |answer: &str, lang: &str, expect: &str, slot: &str| session.engine.rules_out(answer, lang, expect, slot);
    let mut wrong = Vec::new();
    for (lang, expect, slot, meant, not) in RULED_OUT {
        wrong.extend(ruled_out(meant, lang, expect, slot).then_some(*meant));
        wrong.extend(not.iter().filter(|said| !ruled_out(said, lang, expect, slot)));
    }
    wrong.extend(MEANT.iter().filter(|(lang, expect, slot, said)| ruled_out(said, lang, expect, slot)).map(|m| m.3));
    assert_eq!(wrong, Vec::<&str>::new());
}
