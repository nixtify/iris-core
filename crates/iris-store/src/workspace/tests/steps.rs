//! Steps: what they collect, when they close, how long they are kept.

use super::*;

const DAY: i64 = 24 * 60 * 60 * 1000;

#[test]
fn a_step_collects_several_changes_and_goes_back_as_one() {
    let f = fixture();
    let step = f.begin_step(Origin::Agent, Some("zug-7"), "Notizen ordnen").unwrap();
    f.edit(&step, |e| folder(e, "Schule", None)).unwrap();
    f.user(|e| note(e, "dazwischen", None));
    // the turn waits for a confirmation, the app restarts, the step goes on
    let f = f.reopen();
    f.edit(&step, |e| note(e, "Mathe", Some("Schule"))).unwrap();
    assert!(f.end_step(&step).unwrap());
    let found = f.step(&step).unwrap();
    assert_eq!((found.origin, found.turn_id.as_deref(), found.label.as_str(), found.at), (Origin::Agent, Some("zug-7"), "Notizen ordnen", START));
    assert_eq!(found.state, State::Kept);
    f.undo(&step).unwrap();
    let left: Vec<String> = picture(&f).0.into_keys().map(|(_, id)| id).collect();
    assert_eq!(left, ["dazwischen"]);
}

#[test]
fn closed_and_unknown_steps_take_no_changes() {
    let f = fixture();
    let (kept, _) = f.agent(|e| note(e, "a", None));
    let write = |step: &str| f.edit(step, |e| note(e, "b", None));
    assert!(matches!(write(&kept), Err(Error::StepClosed(_))));
    assert!(matches!(f.set_effects(&kept, &json!([1])), Err(Error::StepClosed(_))));
    f.undo(&kept).unwrap();
    assert!(matches!(write(&kept), Err(Error::StepClosed(_))));
    assert!(matches!(f.undo(&kept), Err(Error::Undone(_))));
    assert!(matches!(write("nie"), Err(Error::NoStep(_))));
    assert!(matches!(f.undo("nie"), Err(Error::NoStep(_))));
    assert!(matches!(f.end_step("nie"), Err(Error::NoStep(_))));
}

#[test]
fn an_open_step_can_be_undone_and_then_stays_closed() {
    let f = fixture();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&step, |e| note(e, "a", None)).unwrap();
    f.undo(&step).unwrap();
    assert!(matches!(f.edit(&step, |e| note(e, "b", None)), Err(Error::StepClosed(_))));
    assert!(!f.end_step(&step).unwrap(), "nothing left to undo");
    assert_eq!(f.step(&step).unwrap().state, State::Undone);
}

#[test]
fn a_step_without_changes_leaves_no_trace() {
    let f = fixture();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    assert!(!f.end_step(&step).unwrap());
    assert!(matches!(f.step(&step), Err(Error::NoStep(_))));
}

#[test]
fn effects_outside_are_kept_and_returned_by_undo() {
    let f = fixture();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    let effects = json!({"entries": [{"id": "timer-1", "before": null}], "tokens": ["volume:7"]});
    f.set_effects(&step, &json!({"entries": []})).unwrap();
    f.set_effects(&step, &effects).unwrap();
    assert!(f.end_step(&step).unwrap(), "effects alone are something to undo");
    let f = f.reopen();
    assert_eq!(f.undo(&step).unwrap().step.effects, effects);
}

#[test]
fn finds_the_latest_step_that_can_be_taken_back() {
    let f = fixture();
    let latest = |since: i64| f.latest_step(Origin::Agent, since, None).unwrap().map(|step| step.id);
    assert_eq!(latest(0), None);
    let (first, _) = f.agent(|e| note(e, "a", None));
    f.pass(1_000);
    let (second, _) = f.agent(|e| set(e, Table::Note, "a", json!({"title": "b"})));
    f.user(|e| note(e, "von Hand", None));
    // the request that asks has a step too, but nothing in it yet
    let asking = f.begin_step(Origin::Agent, None, "").unwrap();
    assert_eq!(latest(0), Some(second.clone()));
    assert_eq!(latest(START + 1_000), Some(second.clone()));
    assert_eq!(latest(START + 1_001), None);
    let undo = f.undo(&second).unwrap().by;
    assert_eq!(latest(0), Some(first), "neither the undo nor what it took back");
    f.undo(&undo).unwrap();
    assert_eq!(latest(0), Some(second), "it stands again");
    f.set_effects(&asking, &json!(["volume:7"])).unwrap();
    assert_eq!(latest(0), Some(asking), "effects alone are something to undo");
}

/// "Take that back and write down milk instead": the request has written before it asks for the step to take back.
#[test]
fn a_request_can_leave_its_own_step_out() {
    let f = fixture();
    let (earlier, _) = f.agent(|e| note(e, "a", None));
    let asking = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&asking, |e| note(e, "Milch", None)).unwrap();
    let latest = |except| f.latest_step(Origin::Agent, 0, except).unwrap().map(|step| step.id);
    assert_eq!(latest(None), Some(asking.clone()));
    assert_eq!(latest(Some(asking.as_str())), Some(earlier.clone()));
    f.undo(&earlier).unwrap();
    assert_eq!(latest(Some(asking.as_str())), None);
    f.edit(&asking, |e| note(e, "Brot", None)).unwrap();
}

#[test]
fn finds_the_open_steps_after_a_restart() {
    let f = fixture();
    let [one, two] = [Origin::Agent, Origin::User].map(|origin| f.begin_step(origin, None, "").unwrap());
    f.agent(|e| note(e, "a", None));
    let f = f.reopen();
    let open = |f: &Fixture| f.open_steps().unwrap().into_iter().map(|step| step.id).collect::<Vec<_>>();
    assert_eq!(open(&f), [one.clone(), two.clone()]);
    f.end_step(&one).unwrap();
    assert_eq!(open(&f), [two]);
}

/// A second [`Workspace`] on the file, as a broadcast receiver opens one, comes in the middle of a turn.
#[test]
fn only_the_first_call_of_a_process_ends_what_the_last_one_left() {
    let f = fixture();
    let [left, empty, by_hand] = [Origin::Agent, Origin::Agent, Origin::User].map(|origin| f.begin_step(origin, None, "").unwrap());
    f.edit(&left, |e| note(e, "a", None)).unwrap();
    f.end_orphans().unwrap();
    assert_eq!(f.step(&left).unwrap().state, State::Kept);
    assert!(matches!(f.step(&empty), Err(Error::NoStep(_))));
    assert_eq!(f.step(&by_hand).unwrap().state, State::Open);
    let running = f.begin_step(Origin::Agent, None, "").unwrap();
    f.edit(&running, |e| note(e, "b", None)).unwrap();
    let second = open(&f.dir, &f.now);
    second.end_orphans().unwrap();
    f.end_orphans().unwrap();
    f.edit(&running, |e| note(e, "c", None)).unwrap();
    f.undo(&left).unwrap();
    assert_eq!(f.column(Table::Note, "c", "title"), "c");
}

#[test]
fn a_step_that_waits_with_its_draft_is_no_orphan() {
    let f = fixture();
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    f.begin_draft(&step, None).unwrap();
    f.end_orphans().unwrap();
    assert_eq!(f.step(&step).unwrap().state, State::Open);
}

fn count(f: &Fixture, table: &str) -> i64 {
    f.raw().query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap()
}

#[test]
fn keeps_30_days_or_100_steps_whichever_is_more() {
    let f = fixture();
    let change = |n: i64| f.agent(|e| if n == 0 { note(e, "a", None).map(drop) } else { set(e, Table::Note, "a", json!({"title": format!("a{n}")})) }).0;
    let old: Vec<String> = (0..120).map(change).collect();
    assert_eq!(count(&f, "step"), 120, "all within 30 days");
    f.pass(30 * DAY);
    change(120);
    assert_eq!(count(&f, "step"), 121, "exactly 30 days are still kept");
    f.pass(1);
    change(121);
    assert_eq!((count(&f, "step"), count(&f, "journal")), (100, 100));
    assert!(matches!(f.undo(&old[21]), Err(Error::NoStep(_))));
    assert!(f.step(&old[22]).is_ok());
    assert_eq!(f.column(Table::Note, "a", "title"), "a121", "only the way back is gone");
}
