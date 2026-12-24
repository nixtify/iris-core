//! What the person changes in the app between two changes of the same request survives the undo of the request.

mod workspace_room;

use iris_core::{Entry, StepId};
use iris_store::lists::{self, item, list, Target};
use serde_json::json;
use workspace_room::*;

fn in_the_app(r: &Room, change: impl FnOnce(&mut Entry)) {
    let mut entry = r.s.engine.store().all(None).remove(0);
    change(&mut entry);
    r.s.engine.store().put(entry);
}

fn only(r: &Room) -> Entry {
    let mut all = r.s.engine.store().all(None);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn move_to(r: &mut Room, step: StepId, title: &str, date: &str) {
    assert_eq!(r.act(step, "reminder.move", json!({"title": title, "date": date, "time": "16:00"}))["ok"], true);
}

/// A reminder of an earlier request, and the step of the next one, which has moved it to the 20th.
fn moved() -> (Room, StepId, Entry) {
    let mut r = room();
    let first = r.step();
    r.act(first, "reminder.create", json!({"title": "Zahnarzt", "date": "2026-11-19", "time": "16:00"}));
    let was = only(&r);
    let step = r.step();
    move_to(&mut r, step, "Zahnarzt", "2026-11-20");
    (r, step, was)
}

#[test]
fn a_new_name_stays_and_the_time_goes_back() {
    let (mut r, step, was) = moved();
    in_the_app(&r, |e| e.title = "Zahnarzt, Karte mitnehmen".into());
    move_to(&mut r, step, "Zahnarzt, Karte mitnehmen", "2026-11-21");
    assert_eq!(names(&r.undo()), [("reminder", "Zahnarzt, Karte mitnehmen", "changed")]);
    assert_eq!(only(&r), Entry { title: "Zahnarzt, Karte mitnehmen".into(), ..was });
}

#[test]
fn a_time_the_person_chose_comes_back() {
    let (mut r, step, was) = moved();
    let chosen = was.due_at.map(|at| at + 5 * 24 * 60 * MINUTE);
    in_the_app(&r, |e| (e.due_at, e.repeat) = (chosen, "daily".into()));
    move_to(&mut r, step, "Zahnarzt", "2026-11-21");
    assert_eq!(names(&r.undo()), [("reminder", "Zahnarzt", "changed")]);
    assert_eq!(only(&r), Entry { due_at: chosen, repeat: "daily".into(), ..was });
}

/// As with every row of the workspace: the undo names what the person has changed and leaves all as it is.
#[test]
fn an_item_stays_on_the_list_the_person_moved_it_to() {
    let mut r = room();
    let first = r.step();
    r.act(first, "list.add", json!({"list": "Einkauf", "items": [{"title": "Milch"}]}));
    let id = r.item("Milch");
    let step = r.step();
    r.act(step, "list.check", json!({"ids": [id]}));
    r.by_hand(|e| {
        let other = list::create(e, "Baumarkt", "", Default::default())?;
        let milk = lists::hits(e, "Milch")?.first.remove(0).row.id;
        item::reopen(e, &milk)?;
        item::move_to(e, &milk, Target::List(&other))
    });
    assert_eq!(r.act(step, "list.check", json!({"ids": [id]}))["ok"], true);
    assert_eq!(r.undo(), json!({"ok": false, "error": "changed_since", "rows": [{"kind": "list_item", "title": "Milch", "reason": "changed"}]}));
    assert_eq!(r.items(), [("Baumarkt".to_string(), "Milch".to_string(), false)]);
}

#[test]
fn what_a_request_made_is_not_deleted_with_what_the_person_added() {
    let mut r = room();
    let step = r.step();
    r.act(step, "reminder.create", json!({"title": "Zahnarzt", "date": "2026-11-19", "time": "16:00"}));
    in_the_app(&r, |e| e.title = "Zahnarzt, Karte mitnehmen".into());
    move_to(&mut r, step, "Zahnarzt, Karte mitnehmen", "2026-11-20");
    let there = only(&r);
    assert_eq!(r.undo(), json!({"ok": false, "error": "changed_since", "kind": "reminder", "title": "Zahnarzt, Karte mitnehmen"}));
    assert_eq!(only(&r), there);
}

/// The phone moves it on when a step ends. That is nobody's change.
#[test]
fn a_timer_sequence_that_went_on_between_two_changes_goes_with_the_request_that_made_it() {
    let mut r = room();
    let step = r.step();
    r.act(step, "timer.sequence", json!({"label": "Kochen", "steps": [{"seconds": 600}, {"seconds": 600}]}));
    let made = only(&r);
    r.later(10 * MINUTE);
    r.s.engine.fired(&made.id);
    assert_ne!(only(&r), made);
    assert_eq!(r.act(step, "timer.extend", json!({"seconds": 60, "label": "Kochen"}))["ok"], true);
    assert_eq!(names(&r.undo()), [("timer", "Kochen", "created")]);
    assert!(r.timers().is_empty());
}

#[test]
fn without_a_change_in_between_all_of_it_goes_back() {
    let (mut r, step, was) = moved();
    move_to(&mut r, step, "Zahnarzt", "2026-11-21");
    r.undo();
    assert_eq!(only(&r), was);
}

#[test]
fn the_name_of_a_timer_sequence_stays_too() {
    let mut r = room();
    let first = r.step();
    r.act(first, "timer.sequence", json!({"label": "Kochen", "steps": [{"seconds": 600}, {"seconds": 600}]}));
    let step = r.step();
    r.act(step, "timer.extend", json!({"seconds": 60, "label": "Kochen"}));
    in_the_app(&r, |e| e.title = "Suppe".into());
    r.later(MINUTE);
    r.act(step, "timer.extend", json!({"seconds": 60, "label": "Suppe"}));
    let extended = only(&r);
    r.undo();
    assert_eq!((only(&r).title.as_str(), only(&r).due_at), ("Suppe", extended.due_at.map(|at| at - 2 * MINUTE)));
}

/// Stopped for a while by the person: what is left counts from when the request found it again.
#[test]
fn a_timer_sequence_that_the_person_stopped_for_a_while_comes_back_with_what_was_left() {
    let mut r = room();
    let first = r.step();
    r.act(first, "timer.sequence", json!({"label": "Kochen", "steps": [{"seconds": 1200}, {"seconds": 600}]}));
    let step = r.step();
    r.act(step, "timer.extend", json!({"seconds": 60, "label": "Kochen"}));
    r.later(MINUTE);
    let by_hand = r.step();
    r.act(by_hand, "timer.pause", json!({"label": "Kochen"}));
    r.later(MINUTE);
    r.act(by_hand, "timer.resume", json!({"label": "Kochen"}));
    r.later(5 * MINUTE);
    let there = only(&r);
    r.act(step, "timer.cancel", json!({"label": "Kochen"}));
    assert!(r.timers().is_empty());
    assert_eq!(names(&r.undo()), [("timer", "Kochen", "deleted")]);
    assert_eq!(only(&r).due_at, there.due_at);
}
