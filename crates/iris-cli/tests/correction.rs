//! A correction right after a request (`specs/correction.spec` has the sentences) when something happened in between that
//! nobody said.

mod workspace_room;

use iris_cli::Session;
use iris_core::{EntryKind, ReplyKind};
use workspace_room::room;

/// Tuesday 2026-11-10, 16:00, Europe/Berlin.
const NOW: i64 = 1_794_322_800_000;

#[test]
fn a_correction_does_not_reach_behind_what_the_app_did_since() {
    let mut s = Session::new(NOW, "Europe/Berlin", "de");
    s.say("Erinnere mich um 18 Uhr an Oma");
    let args = serde_json::json!({"list": "Einkauf", "items": [{"title": "Milch"}]});
    let added = s.engine.execute("list.add", args.as_object().unwrap(), "de", true);
    assert_eq!(added.kind, ReplyKind::Done, "the item was not made: {}", added.text);
    let before = s.store.all(None);
    assert_eq!(s.say("Nein, lieber um 19 Uhr").kind, ReplyKind::Unhandled);
    assert_eq!(s.store.all(None), before);
}

const REQUESTS: [&str; 6] = [
    "Erinnere mich morgen um 9 an Oma",
    "Erinnere mich in 20 Minuten an Oma",
    "Erinnere mich jeden Montag um 9 an Oma",
    "Stell einen Nudel-Timer auf eine halbe Stunde",
    "Stell einen Timer bis 18 Uhr",
    "Verschieb die Erinnerung an Papa auf 20 Uhr",
];

const CORRECTIONS: [&str; 12] =
    ["um 8", "auf 20", "10 Minuten", "abends", "nachts", "am 31. Februar", "am 9. November 2026", "gestern", "heute", "jeden Tag", "sonntags nicht", "um 8 oder 9"];

/// What was set stays, and rings, until something else is set in its place.
#[test]
fn a_correction_that_sets_nothing_changes_nothing() {
    let kept: usize = std::thread::scope(|threads| {
        let runs: Vec<_> = REQUESTS.iter().map(|request| threads.spawn(|| CORRECTIONS.iter().filter(|c| changes_nothing(request, c)).count())).collect();
        runs.into_iter().map(|run| run.join().unwrap()).sum()
    });
    assert!(kept > 20, "only {kept} corrections set nothing: the test looks at too few");
}

/// Whether the correction sets nothing. Then everything has to be as it was, also after "cancel".
fn changes_nothing(request: &str, correction: &str) -> bool {
    let said = format!("{request} / Nein, {correction}");
    let mut s = Session::new(NOW, "Europe/Berlin", "de");
    s.say("Erinnere mich um 17 Uhr an Papa");
    s.say(request);
    let (before, rings) = (sorted(&s), planned(&s));
    let reply = s.say(&format!("Nein, {correction}"));
    if reply.kind == ReplyKind::Done && sorted(&s) != before {
        assert_eq!(sorted(&s).len(), before.len(), "{said}: {}", reply.text);
        return false;
    }
    assert_eq!((sorted(&s), planned(&s)), (before.clone(), rings), "{said}: {}", reply.text);
    s.say("Abbrechen");
    assert_eq!(sorted(&s), before, "{said} / Abbrechen");
    true
}

fn sorted(s: &Session) -> Vec<iris_core::Entry> {
    let mut all = s.store.all(None);
    all.sort_by(|a, b| a.id.cmp(&b.id));
    all
}

/// The entries the phone will ring for.
fn planned(s: &Session) -> Vec<String> {
    let mut ids = s.host.0.lock().unwrap().scheduled.clone();
    ids.sort();
    ids
}

/// With the workspace there, where notes are written and every request leaves a step.
#[test]
fn undo_after_a_correction_takes_back_one_request_at_a_time() {
    for (correction, title_stays) in [("Nein, 10 Minuten", true), ("Nein, am 31. Februar", true), ("Nein, lieber um 10", false)] {
        let mut r = room();
        r.s.say("Notiere Milch");
        r.s.say("Erinnere mich morgen um 9 an Oma");
        let before = sorted(&r.s);
        r.s.say(correction);
        assert_eq!(sorted(&r.s) == before, title_stays, "{correction}");
        assert_eq!((r.s.store.all(Some(EntryKind::Reminder)).len(), r.notes()), (1, vec!["Milch".to_string()]), "{correction}");
        assert!(r.ws.open_steps().unwrap().is_empty(), "{correction}: a step was left open");
        r.s.say("Rückgängig");
        assert_eq!((sorted(&r.s), r.notes()), (Vec::new(), vec!["Milch".to_string()]), "{correction}");
        r.s.say("Rückgängig");
        assert!(r.notes().is_empty(), "{correction}");
        assert!(r.ws.open_steps().unwrap().is_empty());
    }
}

/// After a restart only the workspace knows what the last request did.
#[test]
fn a_correction_that_sets_nothing_leaves_no_trace_in_the_workspace() {
    let after_a_restart = |corrections: &[&str]| {
        let mut r = room();
        r.s.say("Erinnere mich morgen um 9 an Oma");
        corrections.iter().for_each(|said| drop(r.s.say(said)));
        r.s.engine.forget_steps();
        (r.s.say("Rückgängig").text, sorted(&r.s))
    };
    assert_eq!(after_a_restart(&["Nein, 10 Minuten", "Abbrechen"]).0, after_a_restart(&[]).0);
    assert_eq!(after_a_restart(&["Nein, 10 Minuten", "Nein, um 10"]).0, after_a_restart(&[]).0);
}

#[test]
fn a_correction_does_not_reach_behind_a_note_or_a_new_conversation() {
    let mut r = room();
    r.s.say("Erinnere mich morgen um 9 an Oma");
    let before = sorted(&r.s);
    let step = r.step();
    r.note(step, "Brot");
    r.s.engine.settle(&[]);
    r.s.say("Nein, lieber um 10");
    assert_eq!((sorted(&r.s), r.notes()), (before, vec!["Brot".to_string()]));

    let mut r = room();
    r.s.say("Erinnere mich morgen um 9 an Oma");
    let before = sorted(&r.s);
    r.s.engine.conversation_began(iris_core::Host::now_ms(r.s.host.as_ref()) + 1);
    r.s.say("Nein, lieber um 10");
    assert_eq!(sorted(&r.s), before);
}
