//! "Nicht die erste" after a question of the app must never be taken for "die erste": the phone would call that number.

use iris_cli::Session;

/// Language, the value the app asked for (empty: a pick, a yes, or nothing), an answer, and answers that rule something out.
const RULED_OUT: &[(&str, &str, &str, &[&str])] = &[
    ("de", "", "Die erste", &["Nicht die erste", "Die erste nicht", "Nein, nicht die erste", "Nicht Mobil", "Nicht Mobil, sondern Arbeit", "Keine", "Alle außer der ersten", "Ohne die erste", "Vergiss die erste", "Lass die erste weg", "Die erste ist falsch", "Die erste nich", "Die erste, die geht nicht"]),
    ("en", "", "The first one", &["Not the first one", "No, not the first one", "Not mobile", "Neither", "Anyone except the first one", "Anything but the first", "Forget the first one"]),
    ("de", "person", "Ben", &["Nicht Ben", "Ben nicht", "Auf keinen Fall Ben", "Ben, den mag ich nicht", "Ruf Ben nicht an", "Niemanden"]),
    ("en", "person", "Ben", &["Not Ben", "Don't call Ben", "Nobody"]),
    ("de", "place", "Nach Köln", &["Nicht nach Köln", "Nein, nicht nach Köln"]),
    ("en", "place", "To Cologne", &["Not to Cologne"]),
    ("de", "date", "Morgen", &["Nicht morgen", "Morgen nicht"]),
    ("de", "time", "Um 7", &["Nicht um 7"]),
    ("en", "time", "At 7", &["Not at 7"]),
    ("de", "duration", "Fünf Minuten", &["Keine fünf Minuten"]),
    ("de", "app", "Kalender", &["Nicht den Kalender"]),
    ("de", "", "Ja, mach das", &["Ja, aber nicht jetzt"]),
    ("de", "", "Nochmal", &["Nicht nochmal", "Mach das nicht nochmal"]),
    ("en", "", "Do that again", &["Don't do that again"]),
];

/// What has a "not" that rules nothing out, or none at all.
const MEANT: &[(&str, &str, &str)] = &[
    ("de", "title", "Müll nicht vergessen"),
    ("de", "title", "Anna mag keine Nüsse"),
    ("en", "text", "I can not come"),
    ("de", "time", "Um 7, vergiss das nicht"),
    ("de", "time", "Nicht später als 7"),
    ("de", "", "Nein, die zweite"),
    ("de", "", "Nein"),
    // nobody said in which language
    ("", "", "Nicht die erste"),
];

/// A request the app carries out itself: the label the network hears, and the same request with a "not".
const REQUESTS: &[(&str, &str, &str, &[&str])] = &[
    ("de", "navigation", "Nach Köln", &["Nicht nach Köln", "Bitte nicht nach Köln", "Und bitte nicht nach Köln", "Navigiere mich nicht nach Köln"]),
    ("en", "navigation", "Take me to Cologne", &["Not to Cologne", "Please not to Cologne"]),
    ("de", "call", "Ruf Ben an", &["Ruf Ben nicht an", "Ruf alle außer Ben an"]),
    ("de", "open_app", "Öffne die Kamera", &["Öffne nicht die Kamera"]),
    ("de", "memory_remember", "Merk dir, Anna mag das nicht", &["Merk dir das nicht"]),
    ("de", "music_play", "Spiel Kein Schwein ruft mich an", &["Spiel das nicht"]),
    ("de", "search_web", "Such im Internet, warum mein Drucker nicht druckt", &[]),
    // it only tells something, whatever the "not" is about
    ("de", "weather", "Regnet es morgen nicht", &[]),
];

#[test]
fn a_request_with_a_not_is_told_from_one_with_a_not_in_its_words() {
    let session = Session::new(1_794_322_800_000, "Europe/Berlin", "de");
    let mut wrong = Vec::new();
    for (lang, label, meant, not) in REQUESTS {
        wrong.extend(session.engine.rules_out(label, meant, lang, "").then_some(*meant));
        wrong.extend(not.iter().filter(|said| !session.engine.rules_out(label, said, lang, "")));
    }
    assert_eq!(wrong, Vec::<&str>::new());
}

#[test]
fn an_answer_that_names_what_is_not_meant_is_told_from_one_that_is() {
    let session = Session::new(1_794_322_800_000, "Europe/Berlin", "de");
    let ruled_out = |said: &str, lang: &str, slot: &str| session.engine.rules_out(if slot.is_empty() { "op_pick" } else { "op_answer" }, said, lang, slot);
    let mut wrong = Vec::new();
    for (lang, slot, meant, not) in RULED_OUT {
        wrong.extend(ruled_out(meant, lang, slot).then_some(*meant));
        wrong.extend(not.iter().filter(|said| !ruled_out(said, lang, slot)));
    }
    wrong.extend(MEANT.iter().filter(|(lang, slot, said)| ruled_out(said, lang, slot)).map(|m| m.2));
    assert_eq!(wrong, Vec::<&str>::new());
}
