//! What a reminder does when its item is done, opened again, moved or loses its due time. The same must happen whether the
//! agent or the person changes the item, so all of it goes through the functions for items.

use super::*;
use crate::workspace::Was;

fn undated(date: &str) -> Option<Due> {
    Some(Due { date: date.into(), time: None })
}

#[test]
fn done_silences_and_undo_lets_it_ring_again() {
    let f = fixture();
    let item = f.item("Fenster", "2027-01-20T18:00");
    let (relative, absolute) = (f.create(before(&item, 30)), f.create(Content { about: Some(About::Item(item.clone())), ..at_time("x", "2027-01-19T08:00") }));
    let alone = f.at("2027-01-16T07:30", "");
    let (step, out) = f.step(|e| item::complete(e, &item));
    out.unwrap();
    assert_eq!([f.next(&relative), f.next(&absolute), f.next(&alone)], [HELD, HELD, open("2027-01-16T07:30")]);
    assert_eq!(f.look(|r| due(r, None, None)).len(), 1);
    let undone = f.ws.undo(&step).unwrap();
    assert_eq!([f.next(&relative), f.next(&absolute)], [open("2027-01-20T17:30"), open("2027-01-19T08:00")]);
    f.ws.undo(&undone.by).unwrap();
    assert_eq!([f.next(&relative), f.next(&absolute)], [HELD, HELD]);
}

#[test]
fn opened_again_only_what_is_ahead_rings() {
    let f = fixture();
    let item = f.item("Fenster", "2027-01-20T18:00");
    let about = |content| Content { about: Some(About::Item(item.clone())), ..content };
    let early = f.create(about(at_time("früh", "2027-01-16T08:00")));
    let late = f.create(about(at_time("spät", "2027-01-19T08:00")));
    let daily = f.create(about(Content { repeat: "daily".into(), ..at_time("täglich", "2027-01-16T08:00") }));
    let snoozed = f.create(about(at_time("verschoben", "2027-01-16T08:00")));
    f.change(|e| snooze(e, &snoozed, berlin("2027-01-18T12:00")));
    let finished = f.create(about(at_time("weg", "2027-01-19T08:00")));
    f.change(|e| done(e, &finished));
    f.change(|e| item::complete(e, &item));
    assert_eq!([&early, &late, &daily, &snoozed].map(|id| f.next(id)), [HELD, HELD, HELD, HELD]);
    assert_eq!(f.next(&finished), OVER);
    f.set("2027-01-17T09:00");
    f.change(|e| item::reopen(e, &item));
    assert_eq!(f.next(&early), OVER);
    assert_eq!(f.next(&late), open("2027-01-19T08:00"));
    assert_eq!(f.next(&daily), open("2027-01-18T08:00"));
    assert_eq!(f.next(&snoozed), (State::Over, Some("2027-01-18T12:00:00".into())));
    assert_eq!(f.next(&finished), OVER);
}

/// A subtask is done with its item, and the item is open again with a new subtask.
#[test]
fn what_follows_from_another_item_counts_too() {
    let f = fixture();
    let above = f.item("Umzug", "2027-01-20T18:00");
    let below = f.change(|e| item::create(e, Target::Item(&above), &lists::Content { due: due_at("2027-01-18T18:00"), ..lists::Content::titled("Kisten") }));
    let (a, b) = (f.create(before(&above, 10)), f.create(before(&below, 10)));
    f.change(|e| item::complete(e, &above));
    assert_eq!([f.next(&a), f.next(&b)], [HELD, HELD]);
    f.change(|e| item::create(e, Target::Item(&above), &lists::Content::titled("Lampen")));
    assert_eq!([f.next(&a), f.next(&b)], [open("2027-01-20T17:50"), HELD]);
}

#[test]
fn a_relative_one_moves_with_the_due_time_and_another_stays() {
    let f = fixture();
    let item = f.item("Fenster", "2027-01-20T18:00");
    let (relative, absolute) = (f.create(before(&item, 30)), f.create(Content { about: Some(About::Item(item.clone())), ..at_time("x", "2027-01-19T08:00") }));
    let step = f.set_due(&item, due_at("2027-01-22T12:00"));
    assert_eq!([f.next(&relative), f.next(&absolute)], [open("2027-01-22T11:30"), open("2027-01-19T08:00")]);
    f.ws.undo(&step).unwrap();
    assert_eq!(f.next(&relative), open("2027-01-20T17:30"));
    // one that has rung rings for the new time
    f.rings(&relative);
    assert_eq!(f.next(&relative), OVER);
    f.set_due(&item, due_at("2027-01-25T12:00"));
    assert_eq!(f.next(&relative), open("2027-01-25T11:30"));
    // into the past it does not
    f.set_due(&item, due_at("2027-01-20T12:00"));
    assert_eq!(f.next(&relative), OVER);
}

#[test]
fn moved_while_it_is_done_it_goes_on_waiting() {
    let f = fixture();
    let item = f.item("Fenster", "2027-01-20T18:00");
    let id = f.create(before(&item, 30));
    f.change(|e| item::complete(e, &item));
    f.set_due(&item, due_at("2027-01-22T12:00"));
    assert_eq!(f.next(&id), HELD);
    f.change(|e| item::reopen(e, &item));
    assert_eq!(f.next(&id), open("2027-01-22T11:30"));
}

#[test]
fn without_a_due_time_a_relative_one_goes_and_comes_back() {
    for due in [None, undated("2027-01-20")] {
        let f = fixture();
        let item = f.item("Fenster", "2027-01-20T18:00");
        let relative = f.create(before(&item, 30));
        let absolute = f.create(Content { about: Some(About::Item(item.clone())), ..at_time("x", "2027-01-19T08:00") });
        let before = f.all();
        let step = f.set_due(&item, due);
        assert_eq!(f.all().iter().map(|r| &r.id).collect::<Vec<_>>(), [&absolute]);
        let undone = f.ws.undo(&step).unwrap();
        assert_eq!(f.all(), before);
        f.ws.undo(&undone.by).unwrap();
        assert!(!f.all().iter().any(|r| r.id == relative));
    }
}

/// The due time comes from a step and the person has hung a reminder on it since: taking it back would take that along
/// without a word.
#[test]
fn an_undo_does_not_take_a_later_reminder_along() {
    let f = fixture();
    let item = f.item("Fenster", "2027-01-20T18:00");
    f.set_due(&item, undated("2027-01-20"));
    let step = f.set_due(&item, due_at("2027-01-20T18:00"));
    let id = f.create(before(&item, 30));
    match f.ws.undo(&step) {
        Err(crate::workspace::Error::Refused(problems)) => {
            assert_eq!(problems.iter().map(|p| (p.id.as_str(), p.name.as_str(), p.reason.code())).collect::<Vec<_>>(), [(id.as_str(), "Fenster", "no_due_time")]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(f.next(&id), open("2027-01-20T17:30"));
}

#[test]
fn in_another_list_nothing_changes() {
    let f = fixture();
    let item = f.item("Fenster", "2027-01-20T18:00");
    let id = f.create(before(&item, 30));
    let before = f.get(&id);
    f.change(|e| {
        let list = lists::list::create(e, "Garten", "", Default::default())?;
        item::move_to(e, &item, Target::List(&list))
    });
    assert_eq!(f.get(&id), before);
}

/// All in one change, as an answer to one sentence: what counts is how it ends.
#[test]
fn several_changes_at_once_count_as_one() {
    let f = fixture();
    let other = f.item("Fenster", "2027-01-20T18:00");
    let list = f.look(|r| item::get(r, &other)).list_id;
    let new = |e: &mut Edit| item::create(e, Target::List(&list), &lists::Content { due: due_at("2027-01-18T18:00"), ..lists::Content::titled("Kisten") });
    let moved = f.change(|e| {
        let item = new(e)?;
        let id = create(e, &before(&item, 10))?;
        item::update(e, &item, |c| c.due = due_at("2027-01-19T18:00"))?;
        Ok(id)
    });
    assert_eq!(f.next(&moved), open("2027-01-19T17:50"));
    let held = f.change(|e| {
        let item = new(e)?;
        let id = create(e, &before(&item, 10))?;
        item::complete(e, &item)?;
        Ok(id)
    });
    assert_eq!(f.next(&held), HELD);
}

/// A due time in another zone is a moment there.
#[test]
fn the_zone_of_the_item_counts() {
    let f = fixture();
    let item = f.item("Anruf", "2027-01-20T18:00");
    let id = f.create(before(&item, 15));
    f.set_due(&item, Some(Due { date: "2027-01-20".into(), time: Some(DueTime { time: "18:00".into(), zone: "America/New_York".into() }) }));
    assert_eq!(f.next(&id), open("2027-01-20T23:45"));
}

/// The answer to "take that back" names each thing once: the item, and a reminder only where something else came of it.
#[test]
fn an_undo_does_not_name_a_reminder_that_only_followed() {
    let f = fixture();
    let (keller, garage) = (f.item("Keller", "2027-01-16T18:00"), f.item("Garage", "2027-01-16T18:00"));
    let own = Content { title: Some("Schlüssel".into()), ..before(&keller, 60) };
    let id = f.create(own);
    f.create(before(&garage, 5));
    let undone = |step: String| {
        let changes = f.ws.undo(&step).unwrap().changes;
        changes.into_iter().map(|change| (change.row.name, change.was)).collect::<Vec<_>>()
    };
    let said = |name: &str, was| (name.to_string(), was);

    let moved = f.set_due(&keller, due_at("2027-01-17T18:00"));
    assert_eq!(undone(moved), [said("Keller", Was::Changed)]);
    let (deleted, _) = f.step(|e| item::delete(e, &[&garage], false));
    assert_eq!(undone(deleted), [said("Garage", Was::Deleted)]);
    let (added, _) = f.step(|e| create(e, &before(&keller, 5)));
    assert_eq!(undone(added), [said("Keller", Was::Created)]);
    let (snoozed, _) = f.step(|e| snooze(e, &id, berlin("2027-01-15T12:00")));
    assert_eq!(undone(snoozed), [said("Schlüssel", Was::Changed)]);

    // without the due time it was gone, which the item does not say
    let mut both = undone(f.set_due(&keller, None));
    both.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(both, [said("Keller", Was::Changed), said("Schlüssel", Was::Deleted)]);
}
