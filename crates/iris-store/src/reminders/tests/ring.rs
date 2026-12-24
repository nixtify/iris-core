//! Ringing, putting off, being done, and taking back what has rung since.

use super::*;
use crate::workspace::Rang;

#[test]
fn one_that_repeats_goes_on_and_another_is_over() {
    let f = fixture();
    let (daily, once) = (f.at("2027-01-15T10:00", "daily"), f.at("2027-01-15T11:00", ""));
    assert_eq!(f.rings(&daily).unwrap(), "2027-01-16T10:00:00");
    assert_eq!(f.rings(&once), None);
    assert_eq!(f.next(&once), OVER);
    assert_eq!(f.rings(&daily).unwrap(), "2027-01-17T10:00:00");
}

/// Told late, or twice, or of a time that is no longer planned.
#[test]
fn only_what_was_planned_counts() {
    let f = fixture();
    let id = f.at("2027-01-15T10:00", "daily");
    let planned = f.get(&id).next.unwrap();
    let rang = |at: i64| f.ws.rang(&id, at).unwrap();
    let tomorrow = berlin("2027-01-16T10:00");
    assert_eq!(rang(planned - 1), Rang { counts: false, next: Some(planned) });
    f.set("2027-01-15T10:01");
    assert_eq!(rang(planned), Rang { counts: true, next: Some(tomorrow) });
    assert_eq!(rang(planned), Rang { counts: false, next: Some(tomorrow) });
    f.change(|e| update(e, &id, |c| c.when = at_time("", "2027-01-20T10:00").when));
    assert_eq!(rang(tomorrow), Rang { counts: false, next: Some(berlin("2027-01-20T10:00")) });
    assert_eq!(f.ws.rang("weg", planned).unwrap(), Rang { counts: false, next: None });
    // the clock was set back in the moment it rang: it does not ring for the same time again
    f.set("2027-01-20T09:00");
    assert_eq!(rang(berlin("2027-01-20T10:00")), Rang { counts: true, next: Some(berlin("2027-01-21T10:00")) });
}

#[test]
fn a_phone_that_was_off_rings_once_for_all_it_missed() {
    let f = fixture();
    let (daily, once) = (f.at("2027-01-15T10:00", "daily"), f.at("2027-01-16T10:00", ""));
    f.at("2027-02-16T10:00", "");
    f.set("2027-01-25T12:00");
    let now = berlin("2027-01-25T12:00");
    let missed = f.look(|r| due(r, None, Some(now)));
    assert_eq!(missed.iter().map(|r| &r.id).collect::<Vec<_>>(), [&daily, &once]);
    assert_eq!(f.look(|r| due(r, Some(now), None)).len(), 1);
    assert_eq!(f.ws.rang(&daily, missed[0].next.unwrap()).unwrap().next, Some(berlin("2027-01-26T10:00")));
    assert_eq!(f.ws.rang(&once, missed[1].next.unwrap()).unwrap().next, None);
}

/// 02:30 does not exist on 28 March 2027: it rings at 03:30 and is back at 02:30 the day after, also when it was renamed in
/// between.
#[test]
fn the_wished_time_outlives_the_change_of_the_clocks() {
    let f = fixture();
    f.set("2027-03-26T12:00");
    let id = f.at("2027-03-27T02:30", "daily");
    assert_eq!(f.rings(&id).unwrap(), "2027-03-28T03:30:00");
    let (step, out) = f.step(|e| update(e, &id, |c| c.title = Some("Glas".into())));
    out.unwrap();
    assert_eq!(f.next(&id), open("2027-03-28T03:30"));
    f.ws.undo(&step).unwrap();
    assert_eq!(f.rings(&id).unwrap(), "2027-03-29T02:30:00");
}

#[test]
fn put_off_it_rings_then() {
    let f = fixture();
    let once = f.at("2027-01-15T10:00", "");
    f.rings(&once);
    f.change(|e| snooze(e, &once, berlin("2027-01-15T10:10")));
    assert_eq!(f.next(&once), (State::Over, Some("2027-01-15T10:10:00".into())));
    assert_eq!(f.rings(&once), None);
    // put off before it rings, it does not ring for the old time
    let early = f.at("2027-01-15T12:00", "");
    f.change(|e| snooze(e, &early, berlin("2027-01-15T13:00")));
    assert_eq!(f.next(&early).1.unwrap(), "2027-01-15T13:00:00");
    assert_eq!(f.rings(&early), None);
    // one that repeats keeps its next time
    let daily = f.at("2027-01-15T14:00", "daily");
    f.rings(&daily);
    f.change(|e| snooze(e, &daily, berlin("2027-01-15T14:10")));
    assert_eq!(f.rings(&daily).unwrap(), "2027-01-16T14:00:00");
    f.change(|e| snooze(e, &daily, berlin("2027-01-18T00:00")));
    assert_eq!(f.rings(&daily).unwrap(), "2027-01-17T14:00:00");
    assert_eq!(f.rings(&daily).unwrap(), "2027-01-18T00:00:00");
}

/// The person was quicker than the host, which has not told of the ringing yet.
#[test]
fn put_off_or_done_before_the_ringing_was_told() {
    for repeat in ["", "daily"] {
        let f = fixture();
        let (off, finished) = (f.at("2027-01-15T10:00", repeat), f.at("2027-01-15T10:00", repeat));
        let tomorrow = (repeat == "daily").then(|| "2027-01-16T10:00:00".to_string());
        f.set("2027-01-15T10:01");
        f.change(|e| snooze(e, &off, berlin("2027-01-15T10:10")));
        f.change(|e| done(e, &finished));
        assert_eq!(f.next(&off).1.unwrap(), "2027-01-15T10:10:00");
        assert_eq!(f.next(&finished).1, tomorrow);
        for id in [&off, &finished] {
            assert!(!f.ws.rang(id, berlin("2027-01-15T10:00")).unwrap().counts);
        }
        assert_eq!(f.rings(&off), tomorrow);
    }
}

#[test]
fn done_is_about_the_reminder_and_not_the_item() {
    let f = fixture();
    let item = f.item("Fenster", "2027-01-20T18:00");
    let id = f.create(before(&item, 30));
    f.change(|e| done(e, &id));
    assert_eq!(f.next(&id), OVER);
    assert_eq!(f.look(|r| item::get(r, &item)).completed_at, None);
    let daily = f.at("2027-01-16T10:00", "daily");
    f.change(|e| snooze(e, &daily, berlin("2027-01-15T10:00")));
    f.change(|e| done(e, &daily));
    assert_eq!(f.next(&daily), open("2027-01-16T10:00"));
}

/// Ringing is nobody's change, so it stands in the way of nothing.
#[test]
fn what_has_rung_can_be_taken_back() {
    for repeat in ["", "daily"] {
        let f = fixture();
        let (step, id) = f.step(|e| create(e, &Content { repeat: repeat.into(), ..at_time("Müll", "2027-01-15T10:00") }));
        let id = id.unwrap();
        f.rings(&id);
        assert_eq!(f.ws.latest_step(Origin::Agent, 0, None).unwrap().unwrap().id, step);
        f.change(|e| snooze(e, &id, berlin("2027-01-15T10:10")));
        let undone = f.ws.undo(&step).unwrap();
        assert_eq!(f.all(), []);
        f.ws.undo(&undone.by).unwrap();
        assert_eq!(f.next(&id).1.unwrap(), "2027-01-15T10:10:00", "as far as it was");
    }
}

/// The time goes back, but not to one that is over: that would ring again.
#[test]
fn after_ringing_an_old_time_is_planned_anew() {
    let f = fixture();
    let id = f.at("2027-01-15T20:00", "");
    let (step, out) = f.step(|e| update(e, &id, |c| c.when = at_time("", "2027-01-15T10:00").when));
    out.unwrap();
    f.rings(&id);
    f.ws.undo(&step).unwrap();
    assert_eq!(f.next(&id), open("2027-01-15T20:00"));

    let daily = f.at("2027-01-15T11:00", "daily");
    let (step, out) = f.step(|e| update(e, &daily, |c| c.when = at_time("", "2027-01-15T12:00").when));
    out.unwrap();
    f.rings(&daily);
    f.ws.undo(&step).unwrap();
    assert_eq!(f.next(&daily), open("2027-01-16T11:00"));
}

/// The same when the time follows from the item.
#[test]
fn after_ringing_a_due_time_that_goes_back_takes_it_along() {
    let f = fixture();
    let item = f.item("Fenster", "2027-01-20T18:00");
    let id = f.create(before(&item, 30));
    let step = f.set_due(&item, due_at("2027-01-15T18:00"));
    f.rings(&id);
    assert_eq!(f.next(&id), OVER);
    let undone = f.ws.undo(&step).unwrap();
    assert_eq!(f.next(&id), open("2027-01-20T17:30"));
    f.ws.undo(&undone.by).unwrap();
    assert!(f.next(&id).1.is_none_or(|next| next < "2027-01-15T18:00".into()));
}

/// Nothing that was still to come is lost: brought back after its time, it rings at once.
#[test]
fn brought_back_after_its_time_it_still_rings() {
    let f = fixture();
    let id = f.at("2027-01-16T10:00", "");
    let (step, out) = f.step(|e| delete(e, &id));
    out.unwrap();
    f.set("2027-01-17T09:00");
    f.ws.undo(&step).unwrap();
    assert_eq!(f.look(|r| due(r, None, Some(berlin("2027-01-17T09:00")))).len(), 1);
}

/// An undo that was taken back itself counts again once the step is undone anew, and its id brings back the same row. What it
/// knows of the ringing is old by then.
#[test]
fn brought_back_by_an_older_undo_it_does_not_ring_again() {
    for (repeat, after) in [("", (State::Over, None)), ("daily", open("2027-01-16T10:00"))] {
        let f = fixture();
        let (made, id) = f.step(|e| create(e, &Content { repeat: repeat.into(), ..at_time("Müll", "2027-01-15T10:00") }));
        let id = id.unwrap();
        let older = f.ws.undo(&made).unwrap().by;
        f.ws.undo(&older).unwrap();
        f.rings(&id);
        f.ws.undo(&made).unwrap();
        assert_eq!(f.all(), []);
        f.ws.undo(&older).unwrap();
        assert_eq!(f.next(&id), after, "{repeat}");
    }
}

/// The same when the step had first put it off and then deleted it.
#[test]
fn a_deletion_with_more_before_it_knows_of_the_ringing_too() {
    let f = fixture();
    let id = f.at("2027-01-15T10:00", "daily");
    let (deleted, done) = f.step(|e| {
        snooze(e, &id, berlin("2027-01-15T12:00"))?;
        delete(e, &id)
    });
    done.unwrap();
    let back = f.ws.undo(&deleted).unwrap().by;
    assert_eq!(f.next(&id), open("2027-01-15T10:00"));
    f.rings(&id);
    f.ws.undo(&back).unwrap();
    f.ws.undo(&deleted).unwrap();
    assert_eq!(f.next(&id), open("2027-01-16T10:00"));
}

/// The steps of the ringing do not push out what the person can take back.
#[test]
fn ringing_does_not_use_up_the_undo() {
    let f = fixture();
    let (step, out) = f.step(|e| crate::notes::note::create(e, None, "Idee", ""));
    out.unwrap();
    let id = f.at("2027-01-15T10:00", "daily");
    for _ in 0..150 {
        f.rings(&id);
    }
    f.ws.undo(&step).unwrap();
    assert!(f.ws.latest_step(Origin::System, 0, None).unwrap().is_some());
}

#[test]
fn the_host_hears_that_the_plan_has_changed() {
    let f = fixture();
    let id = f.at("2027-01-15T10:00", "daily");
    let heard = Arc::new(std::sync::Mutex::new(Vec::new()));
    let told = heard.clone();
    f.ws.on_change(move |tables| told.lock().unwrap().push(tables.to_vec()));
    f.rings(&id);
    assert_eq!(*heard.lock().unwrap(), [[Table::Reminder]]);
}
