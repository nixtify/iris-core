//! A title may hold any punctuation: a task, an appointment and a reminder keep it word for word, and a reminder is found
//! again by it. Against the real engine; the titles are invented; now is Wednesday, 2026-11-18, 14:00 in Berlin.

use iris_cli::Session;
use iris_core::actions::{registry, Checked, Reject, Rejection};
use iris_core::EntryKind;
use jiff::Zoned;
use serde_json::{json, Value};

const TITLES: [&str; 6] = ["Arbeitsheft S. 12 Nr. 3", "Mathe: Übung 4", r"Kino; Karten \ Popcorn, 2x", "Wer holt Oma ab?", "„Faust“ lesen [Akt 1]", "Müll!"];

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

fn remind(s: &mut Session, titles: &[&str]) {
    for title in titles {
        assert_eq!(call(s, "reminder.create", json!({"title": title, "date": "2026-11-20", "time": "09:00"}))["ok"], true, "{title}");
    }
}

/// The titles of the reminders that are left, in the order of the alphabet.
fn left(s: &Session) -> Vec<String> {
    let mut titles: Vec<String> = s.store.all(Some(EntryKind::Reminder)).into_iter().map(|e| e.title).collect();
    titles.sort();
    titles
}

#[test]
fn a_task_and_an_appointment_get_the_title_word_for_word() {
    for title in TITLES {
        let mut s = session();
        assert_eq!(call(&mut s, "task.create", json!({"title": title, "date": "2026-11-19"}))["title"], title);
        assert_eq!(call(&mut s, "calendar.event", json!({"title": title, "date": "2026-11-19", "time": "15:00"}))["title"], title);
        let world = s.host.0.lock().unwrap();
        assert_eq!((world.tasks[0].0.title.as_str(), world.events[0].title.as_str()), (title, title));
    }
}

#[test]
fn the_question_about_an_appointment_quotes_its_title() {
    let mut s = session();
    let checked = check("calendar.event", &json!({"title": "Mathe: Übung 4", "date": "2026-11-19", "time": "15:00"})).unwrap();
    let asked = s.engine.execute(&checked.id, &checked.args, "de", false);
    assert!(asked.text.contains("„Mathe: Übung 4“"), "{}", asked.text);
    s.say("Ja");
    assert_eq!(s.host.0.lock().unwrap().events[0].title, "Mathe: Übung 4");
}

#[test]
fn a_reminder_is_moved_renamed_and_deleted_by_its_title() {
    for title in TITLES {
        let mut s = session();
        remind(&mut s, &["Zahnarzt", title]);
        let moved = call(&mut s, "reminder.move", json!({"title": title, "date": "2026-11-21", "time": "10:00"}));
        assert_eq!((&moved["title"], &moved["at"]), (&json!(title), &json!("2026-11-21T10:00")), "{moved}");
        let new = format!("{title} (neu: 2.)");
        let renamed = call(&mut s, "reminder.rename", json!({"title": title, "new_title": new}));
        assert_eq!((&renamed["title"], &renamed["was"]), (&json!(new), &json!(title)), "{renamed}");
        assert_eq!(call(&mut s, "reminder.delete", json!({"title": new}))["title"], new);
        assert_eq!(left(&s), ["Zahnarzt"]);
    }
}

#[test]
fn a_title_is_still_one_line_of_at_most_80_characters() {
    let (date, time) = ("2026-11-20", "09:00");
    for bad in ["Milch\nBrot", "Milch\r\nBrot", "Milch\tBrot", "Milch\u{2028}Brot", "Milch\u{7}", "  ", &"a".repeat(81)] {
        for (action, field, args) in [
            ("task.create", "title", json!({"title": bad})),
            ("calendar.event", "title", json!({"title": bad, "date": date, "time": time})),
            ("reminder.create", "title", json!({"title": bad, "date": date, "time": time})),
            ("reminder.delete", "title", json!({"title": bad})),
            ("reminder.move", "title", json!({"title": bad, "date": date, "time": time})),
            ("reminder.rename", "title", json!({"title": bad, "new_title": "Oma"})),
            ("reminder.rename", "new_title", json!({"title": "Oma", "new_title": bad})),
        ] {
            let refused = check(action, &args).unwrap_err();
            assert_eq!((refused.reason, refused.at.as_deref()), (Reject::Text, Some(field)), "{action} {bad:?}");
        }
    }
}

#[test]
fn quotes_around_a_title_and_punctuation_after_it_do_not_matter() {
    for (kept, named) in [
        ("Müll", "Müll."),
        ("Müll.", "Müll"),
        ("Müll!", "„Müll“"),
        ("„Müll“", "müll"),
        ("„Müll.“", "\"Müll\"."),
        ("Wer holt Oma ab?", "Wer holt Oma ab"),
        ("Arbeitsheft S. 12 Nr. 3", "Arbeitsheft S. 12 Nr. 3."),
        // white space inside: a double space, or the no-break space of a typesetter
        ("Arbeitsheft  S.\u{a0}12", "Arbeitsheft S. 12"),
        // a part of the title, as before
        ("Arbeitsheft S. 12 Nr. 3", "„S. 12“"),
    ] {
        let mut s = session();
        remind(&mut s, &["Zahnarzt", kept]);
        assert_eq!(call(&mut s, "reminder.delete", json!({"title": named}))["title"], kept, "{named}");
        assert_eq!(left(&s), ["Zahnarzt"]);
    }
    // a whole title goes before one that only contains the words
    let mut s = session();
    remind(&mut s, &["Müll rausbringen", "Müll."]);
    assert_eq!(call(&mut s, "reminder.delete", json!({"title": "Müll"}))["title"], "Müll.");
}

#[test]
fn a_title_that_could_be_several_is_not_guessed() {
    let mut s = session();
    remind(&mut s, &["Müll.", "Müll!"]);
    for named in ["Müll", "„Müll“", "Müll?"] {
        let unclear = call(&mut s, "reminder.delete", json!({"title": named}));
        assert_eq!((&unclear["error"], unclear["choices"].as_array().unwrap().len()), (&json!("ambiguous"), 2), "{named}");
    }
    // the same words, but one of them is exactly what was said
    assert_eq!(call(&mut s, "reminder.delete", json!({"title": "Müll!"}))["title"], "Müll!");
    assert_eq!(left(&s), ["Müll."]);
}

#[test]
fn punctuation_alone_names_only_a_title_that_is_just_that() {
    let mut s = session();
    remind(&mut s, &["Oma", "..."]);
    for named in ["?", "„“", "!"] {
        assert_eq!(call(&mut s, "reminder.delete", json!({"title": named}))["error"], "not_found", "{named}");
    }
    assert_eq!(call(&mut s, "reminder.delete", json!({"title": "..."}))["title"], "...");
    assert_eq!(left(&s), ["Oma"]);
}

#[test]
fn offline_a_spoken_title_does_not_name_the_shorter_one_in_it() {
    // speech has no colon, and the offline path deletes without a question
    let mut s = session();
    remind(&mut s, &["Mathe", "Mathe: Übung 4", "Arbeitsheft S. 12", "Arbeitsheft"]);
    s.say("Lösche die Erinnerung Mathe Übung 4");
    assert_eq!(left(&s), ["Arbeitsheft", "Arbeitsheft S. 12", "Mathe"]);
    s.say("Lösche die Erinnerung Arbeitsheft S. 12");
    assert_eq!(left(&s), ["Arbeitsheft", "Mathe"]);
    // two that sound the same: the one that is written as it was said
    for titles in [["Müll", "Müll!"], ["Müll!", "Müll"]] {
        let mut s = session();
        remind(&mut s, &titles);
        s.say("Lösche die Erinnerung Müll");
        assert_eq!(left(&s), ["Müll!"]);
    }
    // nothing but punctuation is in no sentence
    let mut s = session();
    remind(&mut s, &["...", "Oma"]);
    s.say("Lösche die Erinnerung Oma");
    assert_eq!(left(&s), ["..."]);
}

#[test]
fn offline_a_title_inside_another_word_is_not_named() {
    // nothing asks before the offline path deletes
    for (titles, said, kept) in [
        (vec!["Tee.", "Teewurst kaufen"], "Teewurst", vec!["Tee."]),
        (vec!["Tee", "Teewurst kaufen"], "Teewurst", vec!["Tee"]),
        (vec!["Ei!", "Zahnarzt"], "Arbeit", vec!["Ei!", "Zahnarzt"]),
        (vec!["Ei", "Zahnarzt"], "Arbeit", vec!["Ei", "Zahnarzt"]),
        (vec!["Mathe!"], "Mathematik", vec!["Mathe!"]),
        (vec!["1.", "Zahnarzt"], "Übung 12", vec!["1.", "Zahnarzt"]),
        (vec!["A)", "Zahnarzt"], "Oma anrufen", vec!["A)", "Zahnarzt"]),
        // the whole word, at the end of the sentence and inside it
        (vec!["Tee.", "Teewurst kaufen"], "Tee", vec!["Teewurst kaufen"]),
        (vec!["Tee.", "Zahnarzt"], "Tee bitte", vec!["Zahnarzt"]),
    ] {
        let mut s = session();
        remind(&mut s, &titles);
        s.say(&format!("Lösche die Erinnerung {said}"));
        assert_eq!(left(&s), kept, "{titles:?}: {said}");
    }
}

#[test]
fn offline_a_title_is_compared_by_its_words_whatever_stands_between_them() {
    for (titles, said) in [(["Mathe/Deutsch", "Mathe"], "Mathe Deutsch"), (["E-Mail an Chef", "Chef"], "E-Mail an Chef"), (["Oma – Geburtstag", "Oma"], "Oma Geburtstag"), (["Mathe: Übung 40", "Mathe: Übung 4"], "Mathe Übung 40")] {
        let mut s = session();
        remind(&mut s, &titles);
        s.say(&format!("Lösche die Erinnerung {said}"));
        assert_eq!(left(&s), [titles[1]], "{said}");
    }
}

#[test]
fn offline_a_yes_deletes_the_reminder_in_the_question_or_none() {
    let asked = || {
        let mut s = session();
        remind(&mut s, &["Müll rausbringen"]);
        let question = s.say("Lösche die Erinnerung Müll trennen");
        assert!(question.text.contains("„Müll rausbringen“"), "{}", question.text);
        let entry = s.store.all(Some(EntryKind::Reminder)).remove(0);
        (s, entry)
    };
    // it has another name by now
    let (mut s, mut entry) = asked();
    entry.title = "Müll trennen und Oma".into();
    s.store.put(entry);
    s.say("Ja");
    assert_eq!(left(&s), ["Müll trennen und Oma"]);
    // it is gone, and another one with its name came
    let (mut s, entry) = asked();
    s.store.delete(&entry.id);
    s.store.put(iris_core::Entry { id: "other".into(), ..entry });
    s.say("Ja");
    assert_eq!(left(&s), ["Müll rausbringen"]);
}

#[test]
fn offline_an_alarm_asks_the_clock_app_for_the_days_that_were_said() {
    for (said, days) in [("Weck mich jeden Montag um 7", vec![1]), ("Weck mich jeden Tag außer Sonntag um 7", vec![1, 2, 3, 4, 5, 6]), ("Weck mich jeden Tag um 7 außer am Wochenende", vec![1, 2, 3, 4, 5]), ("Weck mich montags und mittwochs um 7", vec![1, 3]), ("Weck mich von Freitag bis Montag um 7", vec![1, 5, 6, 7]), ("Weck mich morgen um 7", vec![])] {
        let mut s = session();
        s.say(said);
        assert_eq!(s.host.0.lock().unwrap().alarms.iter().map(|a| a.days.clone()).collect::<Vec<_>>(), [days], "{said}");
    }
    let mut s = session();
    s.say("Weck mich jeden Tag um 7 außer in den Ferien");
    assert!(s.host.0.lock().unwrap().alarms.is_empty());
}

/// Another rhythm than by weekdays, several days that are not said to repeat, and a second time: a guess would ring on the wrong day.
#[test]
fn offline_no_alarm_is_set_when_its_days_are_not_clear() {
    for said in ["Weck mich jeden zweiten Montag um 7", "Weck mich alle zwei Wochen am Montag um 7", "Weck mich am Montag und Dienstag um 7", "Weck mich montags um 7 und dienstags um 8"] {
        let mut s = session();
        let reply = s.say(said);
        assert_eq!((s.host.0.lock().unwrap().alarms.len(), reply.text.contains("nichts geändert")), (0, true), "{said}");
    }
    // the days are clear, but the clock app would ring before the start
    for said in ["Weck mich jeden Tag ab übermorgen um 7", "Weck mich ab 7. Dezember jeden Montag um 7"] {
        let mut s = session();
        let reply = s.say(said);
        assert_eq!((s.host.0.lock().unwrap().alarms.len(), reply.text.contains("keinen gestellt")), (0, true), "{said}: {}", reply.text);
    }
}
