//! Without a model no timer ends that was not named, and a yes ends the one in the question. Against the real engine; the
//! names are invented; now is Wednesday, 2026-11-18, 14:00 in Berlin. The sentences are in `specs/timer_names.spec`.

use iris_cli::Session;
use iris_core::{Entry, EntryKind};
use jiff::Zoned;

fn session() -> Session {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    Session::new(now.timestamp().as_millisecond(), "Europe/Berlin", "de")
}

/// Lets timers of these names run, and no others.
fn run(s: &Session, names: &[&str]) {
    for old in s.store.all(None) {
        s.store.delete(&old.id);
    }
    let now = s.host.0.lock().unwrap().now_ms;
    for (i, name) in names.iter().enumerate() {
        let mut entry = Entry::new(format!("timer-{i}"), EntryKind::Timer, name.to_string(), now, "Europe/Berlin");
        entry.due_at = Some(now + 600_000);
        entry.duration_ms = 600_000;
        s.store.put(entry);
    }
}

/// The names of the timers that are left, in the order of the alphabet.
fn left(s: &Session) -> Vec<String> {
    let mut names: Vec<String> = s.store.all(Some(EntryKind::Timer)).into_iter().map(|e| e.title).collect();
    names.sort();
    names
}

const NAMES: [&str; 10] = ["Ei", "Eier", "Eier hart", "Nudeln", "Nudeln kochen", "Reis", "Tee", "Teekanne", "Pizza im Ofen", "Übung 3"];

/// Every name said against every one and every two of the running timers.
#[test]
fn only_a_timer_with_every_word_that_was_said_ends_at_once() {
    let words = |name: &str| name.to_lowercase().split(' ').map(str::to_string).collect::<Vec<_>>();
    // one engine for all of them: a new one takes longer than a sentence
    let mut s = session();
    for said in NAMES {
        for (i, one) in NAMES.iter().enumerate() {
            for two in &NAMES[i..] {
                let running = if one == two { vec![*one] } else { vec![*one, *two] };
                run(&s, &running);
                s.say("Abbrechen");
                let reply = s.say(&format!("Lösche den Timer {said}")).text;
                let kept = left(&s);
                let ended: Vec<&&str> = running.iter().filter(|name| !kept.contains(&name.to_string())).collect();
                if running.contains(&said) {
                    assert_eq!(ended, [&said], "{said} with {running:?}: {reply}");
                }
                for name in ended {
                    assert!(words(said).iter().all(|w| words(name).contains(w)), "{said} ended {name}: {reply}");
                }
            }
        }
    }
}

#[test]
fn a_yes_ends_the_timer_in_the_question_or_none() {
    let asked = || {
        let mut s = session();
        run(&s, &["Eier"]);
        let question = s.say("Lösche den Timer Nudeln");
        assert!(question.text.contains("„Eier“"), "{}", question.text);
        let entry = s.store.all(Some(EntryKind::Timer)).remove(0);
        (s, entry)
    };
    // it has another name by now
    let (mut s, mut entry) = asked();
    entry.title = "Reis".into();
    s.store.put(entry);
    s.say("Ja");
    assert_eq!(left(&s), ["Reis"]);
    // it is over, and another one with its name was started
    let (mut s, entry) = asked();
    s.store.delete(&entry.id);
    s.store.put(Entry { id: "other".into(), ..entry });
    s.say("Ja");
    assert_eq!(left(&s), ["Eier"]);
}
