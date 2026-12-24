//! The name of a place, an app, a sender, a song or a show may hold any punctuation and reaches the one who looks it up
//! word for word. A unit stays a plain phrase, and the last test says why.
//! The names are invented; now is Wednesday, 2026-11-18, 14:00 in Berlin.

use iris_cli::Session;
use iris_cloud::memory;
use iris_core::actions::{registry, Checked, Reject, Rejection};
use iris_core::host::DeviceAction;
use iris_core::Notice;
use jiff::Zoned;
use serde_json::{json, Value};

fn session() -> Session {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    Session::new(now.timestamp().as_millisecond(), "Europe/Berlin", "de")
}

/// `action` with `args`, checked as a call of the model is.
fn check(action: &str, args: &Value) -> Result<Checked, Rejection> {
    let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
    let now = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    registry().check_call(&action.replace('.', "_"), &args.to_string(), &all, &now)
}

/// Calls `action` as the tool loop does, checked and confirmed, and returns what the model gets.
fn call(s: &mut Session, action: &str, args: Value) -> Value {
    let checked = check(action, &args).unwrap_or_else(|e| panic!("not valid: {action} {args}: {e:?}"));
    s.engine.execute(&checked.id, &checked.args, "de", true).tool_result()
}

/// What the receiver of `action` gets when the model writes `said` for `field`.
fn received(action: &str, field: &str, said: &str) -> String {
    let mut args = match action {
        "music.control" => json!({"action": "play"}),
        "notification.reply" => json!({"message": "Ja."}),
        _ => json!({}),
    };
    args[field] = json!(said);
    let checked = check(action, &args).unwrap_or_else(|e| panic!("not valid: {action} {args}: {e:?}"));
    checked.args[field].as_str().unwrap_or_default().to_string()
}

fn notice(key: &str, title: &str) -> Notice {
    Notice { key: key.into(), app: "Messenger".into(), title: title.into(), text: "Kommst du?".into(), can_reply: true }
}

#[test]
fn a_name_reaches_its_receiver_word_for_word() {
    let fields = [
        ("app.open", "app", "Notizen: Privat!"),
        ("anime.info", "title", "Mond;Tor [Teil 2]"),
        ("lyrics.show", "song", "Hr. Morgen? (Die Beispiele feat. Dr. Takt)"),
        ("memory.recall", "about", "Dr. Muster"),
        ("music.control", "query", "Mr. Brightside"),
        ("navigation.start", "place", "Dr.-Muster-Str. 5, St. Pölten"),
        ("notification.read", "from", "Dr. Muster"),
        ("notification.reply", "from", "Fr. Beispiel: Klasse 9"),
        ("school.exams", "subject", "Kath. Religion"),
        ("school.homework", "subject", "Ev. Religion"),
        ("school.next_lesson", "subject", "Bio."),
        ("search.web", "query", "Was heißt z. B. \"a[0]\" in C++?"),
        ("weather.show", "place", "St. Pölten"),
        ("weather.forecast", "place", "St. Pölten"),
    ];
    for (action, field, said) in fields {
        assert_eq!(received(action, field, said), said, "{action}");
    }
}

#[test]
fn a_name_is_one_line_and_has_an_end() {
    let refused = |said: &str| check("weather.show", &json!({"place": said})).unwrap_err().reason;
    for said in ["St. Pölten\nWien", "St.\u{2028}Pölten", "  ", &"x".repeat(61)] {
        assert_eq!(refused(said), Reject::Text, "{said:?}");
    }
}

#[test]
fn a_sender_is_found_and_answered_by_a_name_with_punctuation() {
    let mut s = session();
    s.host.0.lock().unwrap().notices = vec![notice("a", "Dr. Muster"), notice("b", "Dr. Muster: Praxis"), notice("c", "Kim")];
    let read = call(&mut s, "notification.read", json!({"from": "Dr. Muster: Praxis"}));
    assert_eq!(read["notifications"], json!([{"from": "Dr. Muster: Praxis", "text": "Kommst du?"}]));
    // the exact name goes before the longer one that contains it
    assert_eq!(call(&mut s, "notification.reply", json!({"message": "Ja.", "from": "Dr. Muster"}))["ok"], true);
    assert_eq!(s.host.0.lock().unwrap().replies, [("a".to_string(), "Ja.".to_string())]);
}

/// A point at the end may come from the model's sentence and not from the name.
#[test]
fn a_sender_is_found_without_the_point_behind_the_name() {
    let mut s = session();
    s.host.0.lock().unwrap().notices = vec![notice("a", "Sam"), notice("b", "Kim B.")];
    for (said, title) in [("Sam.", "Sam"), ("Kim B.", "Kim B.")] {
        assert_eq!(call(&mut s, "notification.read", json!({"from": said}))["notifications"][0]["from"], title, "{said}");
    }
    assert_eq!(call(&mut s, "notification.read", json!({"from": "Alex."}))["notifications"], json!([]));
    assert_eq!(call(&mut s, "notification.reply", json!({"message": "Ja.", "from": "Sam."}))["ok"], true);
    assert_eq!(s.host.0.lock().unwrap().replies, [("a".to_string(), "Ja.".to_string())]);
}

#[test]
fn a_search_gets_the_words_as_they_were_said() {
    let mut s = session();
    let query = "St. Pölten: Öffnungszeiten?";
    assert_eq!(call(&mut s, "search.web", json!({"query": query})), json!({"ok": true, "query": query, "opened": "browser"}));
    assert_eq!(s.host.0.lock().unwrap().device, [DeviceAction::WebSearch { query: query.into() }]);
}

#[test]
fn the_memory_is_asked_about_a_name_with_punctuation() {
    let entries = memory::parse("fact_1: Zahnarzt ist Dr. Muster\nfact_2: Spielt Geige\n");
    let found = memory::recall(&entries, &received("memory.recall", "about", "Dr. Muster?"));
    assert_eq!(found.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(), ["fact_1"]);
}

/// The app stores a fact whole under a number of its own, so a colon in it names no other entry. More than one line could.
#[test]
fn a_fact_keeps_its_words_and_stays_one_line() {
    for fact in ["Zahnarzt ist Dr. Muster", "name: Kater der Nachbarin", "Klasse 9 b (Beispielschule), Raum 2.14"] {
        assert_eq!(received("memory.remember", "fact", fact), fact);
        let stored = memory::parse(&format!("name: Ada\nfact_1: {fact}\n"));
        assert_eq!(stored.iter().map(|e| (e.key.as_str(), e.value.as_str())).collect::<Vec<_>>(), [("name", "Ada"), ("fact_1", fact)]);
    }
    for fact in ["Spielt Geige\nname: Bea".to_string(), "x".repeat(141)] {
        let refused = check("memory.remember", &json!({"fact": fact})).unwrap_err();
        assert_eq!((refused.reason, refused.at.as_deref()), (Reject::Text, Some("fact")));
    }
}

/// A unit is looked up in a table without punctuation: an abbreviation is only found because its point is taken off here.
#[test]
fn a_unit_loses_the_point_of_an_abbreviation() {
    assert_eq!(call(&mut session(), "convert.units", json!({"value": 5, "from": "lbs.", "to": "kg."}))["ok"], true);
}
