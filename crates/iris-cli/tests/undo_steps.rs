//! "Take that back" means the whole last request: all halves of a sentence, all actions of one step. Invented examples;
//! now is Wednesday, 2026-11-18, 14:00 in Berlin.

use iris_cli::Session;
use iris_core::actions::registry;
use iris_core::{ReplyKind, StepId};
use jiff::Zoned;
use serde_json::{json, Value};

const MINUTE: i64 = 60_000;

fn session() -> Session {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    Session::new(now.timestamp().as_millisecond(), "Europe/Berlin", "de")
}

/// Carries out `action` as a part of `step`, as a turn of the agent does.
fn act(s: &mut Session, step: StepId, action: &str, mut args: Value) -> Value {
    args["type"] = json!(action);
    let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
    let now = jiff::Timestamp::from_millisecond(s.host.0.lock().unwrap().now_ms).unwrap().in_tz("Europe/Berlin").unwrap();
    let checked = registry().check(&args, &all, &now).unwrap_or_else(|e| panic!("not valid: {args}: {e:?}"));
    s.engine.within(step, |engine| engine.execute_checked(&checked, "de", true)).tool_result()
}

/// The next request is nothing but "take that back".
fn undo(s: &mut Session) -> Value {
    let step = s.engine.begin_step();
    act(s, step, "entry.undo", json!({}))
}

fn add(s: &mut Session, step: StepId, item: &str) {
    assert_eq!(act(s, step, "list.add", json!({"list": "Einkauf", "items": [item]}))["ok"], true);
}

fn titles(s: &Session) -> Vec<String> {
    let mut titles: Vec<String> = s.engine.store().all(None).into_iter().map(|e| e.title).collect();
    titles.sort();
    titles
}

fn later(s: &Session, ms: i64) {
    s.host.0.lock().unwrap().now_ms += ms;
}

fn names(undone: &Value) -> Vec<(&str, &str)> {
    undone["undone"].as_array().unwrap_or_else(|| panic!("{undone}")).iter().map(|e| (e["title"].as_str().unwrap(), e["was"].as_str().unwrap())).collect()
}

#[test]
fn both_halves_of_a_sentence_go_back_together() {
    for (code, said, undo) in [
        ("de", "Stell einen Timer auf 10 Minuten und setz Milch auf die Einkaufsliste", "Mach das rückgängig"),
        ("de", "Setz Käse auf die Einkaufsliste und erinnere mich um 18 Uhr an Oma", "Rückgängig"),
        ("en", "Set a timer for 10 minutes and add milk to my shopping list", "Undo that"),
    ] {
        let mut s = session();
        s.lang = code.into();
        s.say(said);
        assert_eq!(titles(&s).len(), 2, "{said}: {:?}", titles(&s));
        assert_eq!(s.say(undo).kind, ReplyKind::Done);
        assert_eq!(titles(&s), [""; 0], "{said}");
        assert!(s.host.0.lock().unwrap().scheduled.is_empty(), "{said}: nothing rings any more");
    }
}

#[test]
fn all_actions_of_a_step_go_back_together_and_the_steps_one_after_the_other() {
    let mut s = session();
    let first = s.engine.begin_step();
    add(&mut s, first, "Brot");
    let second = s.engine.begin_step();
    act(&mut s, second, "timer.set", json!({"seconds": 600, "label": "Tee"}));
    add(&mut s, second, "Milch");
    act(&mut s, second, "device.dnd", json!({"on": true}));
    act(&mut s, second, "device.volume", json!({"change": "set", "percent": 20}));
    let undone = undo(&mut s);
    assert_eq!(names(&undone), [("Tee", "created"), ("Milch", "created")]);
    assert_eq!(undone["phone_settings"], true);
    assert_eq!(s.host.0.lock().unwrap().restored.len(), 2, "both settings");
    assert_eq!(titles(&s), ["Brot"]);
    assert_eq!(names(&undo(&mut s)), [("Brot", "created")]);
    assert_eq!(undo(&mut s)["error"], "nothing_to_undo");
}

#[test]
fn an_entry_changed_twice_goes_back_to_how_it_was_before_the_step() {
    let mut s = session();
    let first = s.engine.begin_step();
    act(&mut s, first, "reminder.create", json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"}));
    let step = s.engine.begin_step();
    act(&mut s, step, "reminder.rename", json!({"title": "Oma", "new_title": "Oma anrufen"}));
    act(&mut s, step, "reminder.delete", json!({"title": "Oma anrufen"}));
    assert_eq!(names(&undo(&mut s)), [("Oma", "deleted")]);
    assert_eq!(titles(&s), ["Oma"]);
}

#[test]
fn what_a_step_made_and_removed_again_is_nothing_to_take_back() {
    let mut s = session();
    let first = s.engine.begin_step();
    add(&mut s, first, "Brot");
    let step = s.engine.begin_step();
    act(&mut s, step, "timer.set", json!({"seconds": 600, "label": "Tee"}));
    act(&mut s, step, "timer.cancel", json!({"label": "Tee"}));
    assert_eq!(names(&undo(&mut s)), [("Brot", "created")]);
}

#[test]
fn a_request_never_takes_back_its_own_changes() {
    // written first, then taken back: the request before is meant, and writing goes on in the same step
    let mut s = session();
    let first = s.engine.begin_step();
    add(&mut s, first, "Brot");
    let step = s.engine.begin_step();
    add(&mut s, step, "Milch");
    assert_eq!(names(&act(&mut s, step, "entry.undo", json!({}))), [("Brot", "created")]);
    add(&mut s, step, "Käse");
    assert_eq!(titles(&s), ["Käse", "Milch"]);
    assert_eq!(act(&mut s, step, "entry.undo", json!({}))["error"], "nothing_to_undo", "only its own is left");
    assert_eq!(names(&undo(&mut s)), [("Milch", "created"), ("Käse", "created")]);

    // the other way round: "take that back and write milk instead"
    let first = s.engine.begin_step();
    add(&mut s, first, "Brot");
    let step = s.engine.begin_step();
    assert_eq!(names(&act(&mut s, step, "entry.undo", json!({}))), [("Brot", "created")]);
    add(&mut s, step, "Milch");
    assert_eq!(names(&undo(&mut s)), [("Milch", "created")]);
    assert_eq!(titles(&s), [""; 0]);
}

#[test]
fn an_entry_the_request_has_changed_itself_is_not_put_back_over_that() {
    let mut s = session();
    let first = s.engine.begin_step();
    act(&mut s, first, "reminder.create", json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"}));
    let step = s.engine.begin_step();
    act(&mut s, step, "reminder.rename", json!({"title": "Oma", "new_title": "Oma anrufen"}));
    assert_eq!(act(&mut s, step, "entry.undo", json!({})), json!({"ok": false, "error": "changed_since", "kind": "reminder", "title": "Oma"}));
    assert_eq!(titles(&s), ["Oma anrufen"]);
    // nothing is lost: one after the other they go back
    assert_eq!(names(&undo(&mut s)), [("Oma", "changed")]);
    assert_eq!(names(&undo(&mut s)), [("Oma", "created")]);
}

#[test]
fn an_action_outside_of_a_step_is_a_request_of_its_own() {
    let mut s = session();
    let step = s.engine.begin_step();
    add(&mut s, step, "Brot");
    for item in ["Milch", "Käse"] {
        s.engine.execute("list.add", json!({"list": "Einkauf", "items": [item]}).as_object().unwrap(), "de", true);
    }
    assert_eq!(names(&undo(&mut s)), [("Käse", "created")]);
    assert_eq!(names(&undo(&mut s)), [("Milch", "created")]);
    assert_eq!(names(&undo(&mut s)), [("Brot", "created")]);
}

#[test]
fn a_step_goes_on_until_a_later_request_changes_something() {
    let mut s = session();
    let first = s.engine.begin_step();
    add(&mut s, first, "Brot");
    // a later request that only looks changes nothing about that, and neither does one that fails
    let looks = s.engine.begin_step();
    act(&mut s, looks, "timer.show", json!({}));
    assert_eq!(act(&mut s, looks, "timer.cancel", json!({}))["error"], "not_found");
    let new = s.engine.begin_step();
    assert_eq!(s.engine.go_on(first, new), first);
    // one that writes does
    s.say("Setz Milch auf die Einkaufsliste");
    let new = s.engine.begin_step();
    assert_eq!(s.engine.go_on(first, new), new);
    // and so does one that takes something back
    let mut s = session();
    let first = s.engine.begin_step();
    add(&mut s, first, "Brot");
    undo(&mut s);
    let new = s.engine.begin_step();
    assert_eq!(s.engine.go_on(first, new), new);
}

#[test]
fn a_step_can_be_taken_back_for_as_long_as_its_last_change() {
    let mut s = session();
    let step = s.engine.begin_step();
    act(&mut s, step, "reminder.create", json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"}));
    later(&s, 9 * MINUTE);
    add(&mut s, step, "Milch");
    later(&s, 9 * MINUTE);
    assert_eq!(names(&undo(&mut s)), [("Oma", "created"), ("Milch", "created")]);
    add(&mut s, step, "Brot");
    later(&s, 11 * MINUTE);
    assert_eq!(undo(&mut s)["error"], "nothing_to_undo");
    assert_eq!(titles(&s), ["Brot"]);
}

/// Two steps of ten minutes.
fn cooking(s: &mut Session) {
    let step = s.engine.begin_step();
    assert_eq!(act(s, step, "timer.sequence", json!({"label": "Kochen", "steps": [{"seconds": 600}, {"seconds": 600}]}))["ok"], true);
}

fn left(s: &Session) -> i64 {
    let now = s.host.0.lock().unwrap().now_ms;
    s.engine.store().all(None)[0].left_ms(now)
}

#[test]
fn a_sequence_that_went_on_between_two_changes_of_a_step_keeps_it_from_going_back() {
    let mut s = session();
    cooking(&mut s);
    let step = s.engine.begin_step();
    act(&mut s, step, "timer.extend", json!({"seconds": 60}));
    add(&mut s, step, "Milch");
    // the yes to something else comes when the first step is over
    later(&s, 12 * MINUTE);
    act(&mut s, step, "timer.extend", json!({"seconds": 60}));
    let before = s.engine.store().all(None);
    assert_eq!(undo(&mut s), json!({"ok": false, "error": "moved_on", "kind": "timer", "title": "Kochen"}));
    assert_eq!(s.engine.store().all(None), before, "all of it or nothing");
}

#[test]
fn an_extension_goes_off_what_is_left_after_a_pause_was_taken_back() {
    let mut s = session();
    cooking(&mut s);
    let step = s.engine.begin_step();
    act(&mut s, step, "timer.extend", json!({"seconds": 300}));
    let step = s.engine.begin_step();
    act(&mut s, step, "timer.pause", json!({}));
    later(&s, 8 * MINUTE);
    assert_eq!(undo(&mut s)["ok"], true);
    assert_eq!(left(&s), 15 * MINUTE);
    // ten minutes were left without the extension, however long the pause was
    assert_eq!(undo(&mut s)["ok"], true);
    assert_eq!(left(&s), 10 * MINUTE);
}
