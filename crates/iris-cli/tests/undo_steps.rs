//! "Take that back" means the whole last request: all halves of a sentence, all actions of one step. Invented examples;
//! now is Wednesday, 2026-11-18, 14:00 in Berlin.

use iris_cli::Session;
use iris_core::actions::registry;
use iris_core::tool::Risk;
use iris_core::{Entry, EntryKind, ReplyKind, StepId};
use iris_store::lists::{item, list};
use iris_store::notes::{self, note};
use iris_store::refusal::Result;
use iris_store::workspace::{Edit, Origin};
use jiff::Zoned;
use serde_json::{json, Value};

const MINUTE: i64 = 60_000;

/// With a list for shopping and one for ideas, both empty.
fn session() -> Session {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    let s = Session::new(now.timestamp().as_millisecond(), "Europe/Berlin", "de");
    by_hand(&s, |e| ["Einkauf", "Ideen"].iter().try_for_each(|name| list::create(e, name, "", Default::default()).map(drop)));
    s
}

/// The person changes something in the workspace, without Iris.
fn by_hand(s: &Session, change: impl FnOnce(&mut Edit) -> Result<()>) {
    let step = s.workspace.begin_step(Origin::User, None, "").unwrap();
    s.workspace.try_edit(&step, change).unwrap();
    s.workspace.end_step(&step).unwrap();
}

/// The id of the item called `title` in the store.
fn item_id(s: &Session, title: &str) -> String {
    iris_cli::lists::all(&s.workspace).into_iter().find(|item| item.line.item.content.title == title).expect("the item is there").line.item.id
}

/// Everything that is there, in a form to compare.
fn there(s: &Session) -> String {
    let items: Vec<_> = iris_cli::lists::all(&s.workspace).into_iter().map(|item| (item.list, item.line)).collect();
    format!("{:?} {items:?}", s.store.all(None))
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
    assert_eq!(act(s, step, "list.add", json!({"list": "Einkauf", "items": [{"title": item}]}))["ok"], true);
}

/// Of the timers, the reminders and what is on the lists.
fn titles(s: &Session) -> Vec<String> {
    let mut titles: Vec<String> = s.engine.store().all(None).into_iter().map(|e| e.title).collect();
    titles.extend(iris_cli::lists::all(&s.workspace).into_iter().map(|item| item.line.item.content.title));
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
    assert_eq!(names(&undo(&mut s)), [("Käse", "created"), ("Milch", "created")]);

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
        s.engine.execute("list.add", json!({"list": "Einkauf", "items": [{"title": item}]}).as_object().unwrap(), "de", true);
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

/// Timers and reminders go back for ten minutes. What is in the workspace has no such limit.
#[test]
fn a_step_can_be_taken_back_for_as_long_as_its_last_change() {
    let mut s = session();
    let step = s.engine.begin_step();
    act(&mut s, step, "reminder.create", json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"}));
    later(&s, 9 * MINUTE);
    act(&mut s, step, "timer.set", json!({"seconds": 7200, "label": "Milch"}));
    later(&s, 9 * MINUTE);
    assert_eq!(names(&undo(&mut s)), [("Oma", "created"), ("Milch", "created")]);
    act(&mut s, step, "timer.set", json!({"seconds": 7200, "label": "Brot"}));
    later(&s, 11 * MINUTE);
    let late = json!({"ok": false, "error": "cannot_undo", "not_undone": [{"kind": "timer", "title": "Brot", "was": "created"}]});
    assert_eq!(undo(&mut s), late);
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

/// The user changes an entry in the app, without Iris.
fn in_the_app(s: &Session, title: &str, change: impl FnOnce(&mut Entry)) {
    let mut entry = s.store.all(None).into_iter().find(|e| e.title == title).unwrap();
    change(&mut entry);
    s.store.put(entry);
}

#[test]
fn a_repeated_request_is_a_step_of_its_own() {
    for (code, said, again, undo) in [("de", "Stell einen Timer auf 5 Minuten", "Wiederhole das", "Rückgängig"), ("en", "Set a timer for 5 minutes", "Do that again", "Undo that")] {
        let mut s = session();
        s.lang = code.into();
        s.say(said);
        s.say(again);
        assert_eq!(titles(&s).len(), 2, "{again}");
        assert_eq!(s.say(undo).kind, ReplyKind::Done);
        assert_eq!(titles(&s).len(), 1, "{again}: only the repeated one goes back");
    }
}

#[test]
fn what_has_no_way_back_is_named_and_nothing_older_goes_back() {
    let task = |s: &mut Session| {
        s.host.0.lock().unwrap().settings.insert("reminder.destination".into(), "tasks".into());
    };
    for (code, before, said, undo, action, names) in [
        ("de", "Setz Milch auf die Einkaufsliste", "Weck mich um 7", "Rückgängig", "alarm.set", "der Wecker"),
        ("de", "Setz Milch auf die Einkaufsliste", "Erinnere mich morgen um 8 an Müll", "Rückgängig", "task.create", "die Aufgabe"),
        ("de", "Setz Milch auf die Einkaufsliste", "Starte die Stoppuhr", "Rückgängig", "stopwatch.start", "die Stoppuhr"),
        ("en", "Add milk to my shopping list", "Wake me up at 7", "Undo that", "alarm.set", "the alarm"),
    ] {
        let mut s = session();
        s.lang = code.into();
        task(&mut s);
        s.say(before);
        let before_it = there(&s);
        assert_eq!(titles(&s).len(), 1, "{before}");
        assert_eq!(s.say(said).kind, ReplyKind::Done, "{said}");
        // said twice, it is still the last request that is meant
        for _ in 0..2 {
            let r = s.say(undo);
            assert_eq!((r.kind, r.error), (ReplyKind::Failed, Some("cannot_undo")), "{said}: {}", r.text);
            assert!(r.text.contains(names), "{said}: {}", r.text);
            assert_eq!(r.data.unwrap()["not_undone"][0]["did"], action, "{said}");
            assert_eq!(there(&s), before_it, "{said}");
        }
        later(&s, 11 * MINUTE);
        assert_eq!(s.say(undo).error, Some("cannot_undo"), "it is still the last request");
        assert_eq!(there(&s), before_it, "{said}");
    }
}

#[test]
fn the_rest_of_a_request_goes_back_and_what_stays_is_named() {
    let mut s = session();
    s.say("Weck mich um 7 und setz Milch auf die Einkaufsliste");
    assert_eq!(titles(&s), ["Milch"]);
    let r = s.say("Rückgängig");
    assert_eq!((r.kind, r.text.as_str()), (ReplyKind::Done, "Okay, rückgängig gemacht. Das bleibt aber: der Wecker."));
    assert_eq!(r.data.unwrap()["not_undone"], json!([{"did": "alarm.set", "time": "07:00"}]));
    assert_eq!(titles(&s), [""; 0]);
    assert_eq!(s.say("Rückgängig").error, Some("nothing_to_undo"), "the alarm was named already");
}

#[test]
fn a_change_of_the_phone_without_a_way_back_is_named_too() {
    // the phone's own actions, as the host reports them
    let mut s = session();
    let first = s.engine.begin_step();
    add(&mut s, first, "Milch");
    let step = s.engine.begin_step();
    let long = "sehr ".repeat(60);
    s.engine.did(step, "call.start", json!({"contact": "Alex", "note": long, "none": null}).as_object().unwrap());
    let said = undo(&mut s);
    assert_eq!((&said["error"], &said["not_undone"][0]["contact"]), (&json!("cannot_undo"), &json!("Alex")));
    assert_eq!(said["not_undone"][0]["note"].as_str().unwrap().chars().count(), 80, "long texts are cut");
    assert!(said["not_undone"][0].get("none").is_none());
    assert_eq!(titles(&s), ["Milch"]);
    // two calls are one kind of thing to name in a sentence
    s.engine.did(step, "call.start", json!({"contact": "Kim"}).as_object().unwrap());
    let r = s.say("Rückgängig");
    assert_eq!(r.text, "Das kann ich nicht zurücknehmen: der Anruf. Ich habe nichts geändert.");
    assert_eq!(r.data.unwrap()["not_undone"].as_array().unwrap().len(), 2);
    // a setting that can go back does, and what the language has no word for is named in general
    s.engine.did(step, "music.control", json!({"action": "next"}).as_object().unwrap());
    act(&mut s, step, "device.volume", json!({"change": "set", "percent": 20}));
    let r = s.say("Rückgängig");
    assert_eq!(r.text, "Okay, rückgängig gemacht. Das bleibt aber: der Anruf, was dabei am Handy passiert ist.");
    assert_eq!(r.data.unwrap()["phone_settings"], true);
    assert_eq!(titles(&s), ["Milch"]);
    // it is the last thing that happened: a yes to the first request begins a new step
    let new = s.engine.begin_step();
    assert_eq!(s.engine.go_on(first, new), new);
}

#[test]
fn a_stopwatch_that_goes_on_as_before_is_no_change() {
    let mut s = session();
    s.say("Starte die Stoppuhr");
    later(&s, 11 * MINUTE);
    s.say("Setz Milch auf die Einkaufsliste");
    s.say("Starte die Stoppuhr");
    assert_eq!(s.say("Rückgängig").kind, ReplyKind::Done);
    assert_eq!(titles(&s), [""; 0]);
}

#[test]
fn what_the_user_changed_in_the_app_stays() {
    // made by Iris, then extended, ticked off
    let mut s = session();
    s.say("Notiz: Kuchen backen");
    by_hand(&s, |e| {
        let id = notes::all(e)?.remove(0).0.id;
        note::rename(e, &id, "Kuchen backen mit drei Eiern")
    });
    let r = s.say("Rückgängig");
    assert_eq!((r.kind, r.error), (ReplyKind::Failed, Some("changed_since")), "{}", r.text);
    assert_eq!(r.text, "Das hat sich seitdem geändert, deshalb lasse ich es, wie es ist.");
    assert_eq!(s.workspace.try_read(notes::all).unwrap()[0].0.title, "Kuchen backen mit drei Eiern");

    let mut s = session();
    s.say("Setz Milch auf die Einkaufsliste");
    let milk = item_id(&s, "Milch");
    by_hand(&s, |e| item::complete(e, &milk).map(drop));
    assert_eq!(s.say("Rückgängig").error, Some("changed_since"));

    // changed by Iris, then in the app: neither change is lost
    let mut s = session();
    s.say("Erinnere mich um 18 Uhr an Oma");
    s.say("Verschiebe die Erinnerung Oma auf 20 Uhr");
    in_the_app(&s, "Oma", |e| e.title = "Oma anrufen".into());
    let there = s.store.all(None);
    assert_eq!(s.say("Rückgängig").error, Some("changed_since"));
    assert_eq!(s.store.all(None), there);

    // changed by Iris, then deleted in the app: it does not come back
    let id = there[0].id.clone();
    s.store.delete(&id);
    assert_eq!(s.say("Rückgängig").error, Some("changed_since"));
    assert_eq!(titles(&s), [""; 0]);
}

#[test]
fn all_of_a_request_stays_when_the_user_changed_one_of_its_entries() {
    let mut s = session();
    let step = s.engine.begin_step();
    add(&mut s, step, "Milch");
    act(&mut s, step, "list.add", json!({"list": "Ideen", "items": [{"title": "Idee"}]}));
    let idea = item_id(&s, "Idee");
    by_hand(&s, |e| item::update(e, &idea, |content| content.title = "Idee für den Garten".into()));
    assert_eq!(undo(&mut s), json!({"ok": false, "error": "changed_since", "rows": [{"kind": "list_item", "title": "Idee für den Garten", "reason": "changed"}]}));
    assert_eq!(titles(&s), ["Idee für den Garten", "Milch"]);
}

#[test]
fn what_is_gone_already_is_nothing_to_undo_and_nothing_older_goes_back() {
    let mut s = session();
    s.say("Setz Milch auf die Einkaufsliste");
    s.say("Stell einen Nudeltimer auf 1 Minute");
    let timer = s.store.all(Some(EntryKind::Timer)).remove(0);
    later(&s, MINUTE);
    s.engine.fired(&timer.id);
    for _ in 0..2 {
        assert_eq!(s.say("Rückgängig").error, Some("nothing_to_undo"));
        assert_eq!(titles(&s), ["Milch"]);
    }
}

#[test]
fn a_reminder_that_went_to_two_apps_is_named_in_both() {
    let mut s = session();
    s.host.0.lock().unwrap().settings.insert("reminder.destination".into(), "both".into());
    s.say("Setz Milch auf die Einkaufsliste");
    s.say("Erinnere mich morgen um 8 an Müll");
    let r = s.say("Rückgängig");
    assert_eq!(r.data.unwrap()["not_undone"], json!([{"did": "task.create", "title": "Müll"}, {"did": "calendar.event", "title": "Müll"}]));
    assert_eq!(r.text, "Das kann ich nicht zurücknehmen: die Aufgabe, der Termin. Ich habe nichts geändert.");
    assert_eq!(titles(&s), ["Milch"]);
}

#[test]
fn a_sequence_that_a_request_made_goes_back_although_it_has_gone_on() {
    let mut s = session();
    cooking(&mut s);
    let timer = s.store.all(None).remove(0);
    later(&s, 10 * MINUTE);
    s.engine.fired(&timer.id);
    assert_ne!(s.store.all(None), [timer], "the second step runs");
    assert_eq!(names(&undo(&mut s)), [("Kochen", "created")]);
    assert_eq!(titles(&s), [""; 0]);
}

#[test]
fn what_was_turned_off_or_deleted_is_not_said_to_stay() {
    for (code, action, args, says) in [
        ("de", "alarm.dismiss", json!({"time": "07:00"}), "Okay, rückgängig gemacht. Das bleibt aber: das Ausschalten des Weckers."),
        ("en", "alarm.dismiss", json!({"time": "07:00"}), "Okay, undone. This stays, though: turning off the alarm."),
        ("de", "alarm.set", json!({"time": "07:00"}), "Okay, rückgängig gemacht. Das bleibt aber: der Wecker."),
        ("de", "stopwatch.stop", json!({}), "Okay, rückgängig gemacht. Das bleibt aber: das Anhalten der Stoppuhr."),
        ("de", "stopwatch.reset", json!({}), "Okay, rückgängig gemacht. Das bleibt aber: das Zurücksetzen der Stoppuhr."),
    ] {
        let mut s = session();
        s.lang = code.into();
        let tomorrow: Zoned = "2026-11-19T07:00[Europe/Berlin]".parse().unwrap();
        s.host.0.lock().unwrap().next_alarm = Some(tomorrow.timestamp().as_millisecond());
        let before = s.engine.begin_step();
        act(&mut s, before, "stopwatch.start", json!({}));
        let step = s.engine.begin_step();
        add(&mut s, step, "Milch");
        assert_eq!(act(&mut s, step, action, args)["ok"], true, "{action}");
        assert_eq!(s.say(if code == "de" { "Rückgängig" } else { "Undo that" }).text, says);
    }
}

/// An action that takes something away needs words of its own, or the sentence would claim the opposite.
#[test]
fn every_action_that_deletes_without_a_way_back_has_its_own_words() {
    let own_store = ["reminder.", "note.", "tag.", "list.", "timer."];
    for action in registry().all().iter().filter(|a| a.risk == Risk::Delete && !own_store.iter().any(|own| a.id.starts_with(own))) {
        for (code, undo, neutral) in [("de", "Rückgängig", "was dabei am Handy"), ("en", "Undo that", "what happened on the phone")] {
            let mut s = session();
            s.lang = code.into();
            let mut said = |id: &str| {
                let step = s.engine.begin_step();
                s.engine.did(step, id, &Default::default());
                s.say(undo).text
            };
            let family = said(&format!("{}.other", action.id.split('.').next().unwrap()));
            let own = said(&action.id);
            assert!(own != family && !own.contains(neutral), "{}: {own}", action.id);
        }
    }
}
