//! Reminders that must not wait for the yes to the rest of their step.

use super::*;
use crate::notes::note;
use crate::workspace::{Draft, DraftFault, Error as StoreError, Kind, Named, OpenDraft, Table};
use serde_json::json;

/// A step with a draft that is being built, after `first` in the workspace.
fn building<T>(f: &Fixture, first: impl FnMut(&mut Edit) -> Result<T>) -> (T, Draft) {
    let step = f.ws.begin_step(Origin::Agent, None, "ordnen").unwrap();
    let out = f.ws.try_edit_at_once(&step, first).unwrap();
    (out, f.ws.begin_draft(&step, None).unwrap())
}

fn nothing(_: &mut Edit) -> Result<()> {
    Ok(())
}

fn at_once<T>(f: &Fixture, draft: &Draft, change: impl FnMut(&mut Edit) -> Result<T>) -> T {
    f.ws.try_edit_at_once(&draft.step_id, change).unwrap()
}

fn in_draft<T>(f: &Fixture, draft: &Draft, change: impl FnOnce(&mut Edit) -> Result<T>) -> T {
    opened(f, draft).try_edit(change).unwrap()
}

fn opened(f: &Fixture, draft: &Draft) -> OpenDraft {
    f.ws.open_draft(&draft.id).unwrap()
}

fn say_yes(f: &Fixture, draft: &Draft) {
    f.ws.commit_draft(&draft.id, f.ws.freeze_draft(&draft.id).unwrap().revision).unwrap();
}

fn say_no(f: &Fixture, draft: &Draft) -> Vec<Named> {
    f.ws.freeze_draft(&draft.id).unwrap();
    f.ws.reject_draft(&draft.id).unwrap()
}

fn done(f: &Fixture, draft: &Draft) -> Vec<(String, Kind)> {
    opened(f, draft).diff().unwrap().done.into_iter().map(|change| (change.title, change.kind)).collect()
}

fn list(e: &mut Edit, name: &str) -> Result<String> {
    lists::list::create(e, name, "", Default::default())
}

fn about(about: About, at: &str) -> Content {
    Content { about: Some(about), title: None, ..at_time("", at) }
}

const CHANGED: Kind = Kind::Kept { changed: true, moved: false };

/// "Remind me of the stove in ten minutes, and tidy up my notes."
#[test]
fn it_rings_while_the_preview_of_the_rest_is_open() {
    for before_the_draft in [true, false] {
        for yes in [true, false] {
            let f = on_disk();
            let mut remind = |e: &mut Edit| create(e, &at_time("Herd", "2027-01-15T09:10"));
            let (id, draft) = if before_the_draft {
                building(&f, remind)
            } else {
                let ((), draft) = building(&f, nothing);
                (at_once(&f, &draft, &mut remind), draft)
            };
            in_draft(&f, &draft, |e| note::create(e, None, "Küche", ""));
            assert_eq!(f.next(&id), open("2027-01-15T09:10"));
            assert_eq!(done(&f, &draft), [("Herd".to_string(), Kind::Added)]);
            let diff = opened(&f, &draft).diff().unwrap();
            assert_eq!(diff.rows.iter().map(|row| row.title.as_str()).collect::<Vec<_>>(), ["Küche"]);
            assert_eq!(diff.counts.get(&Table::Reminder), None);

            let revision = f.ws.freeze_draft(&draft.id).unwrap().revision;
            assert_eq!(f.rings(&id), None);
            if yes {
                f.ws.commit_draft(&draft.id, revision).unwrap();
            } else {
                assert_eq!(f.ws.reject_draft(&draft.id).unwrap(), []);
            }
            assert_eq!(f.next(&id), OVER, "it does not ring again");
            f.ws.undo(&draft.step_id).unwrap();
            assert_eq!(f.all(), []);
        }
    }
}

#[test]
fn a_no_leaves_it_and_undo_takes_it_back() {
    let f = on_disk();
    let old = f.at("2027-01-15T18:00", "daily");
    let (new, draft) = building(&f, |e| create(e, &at_time("Oma", "2027-01-15T10:00")));
    at_once(&f, &draft, |e| {
        snooze(e, &new, berlin("2027-01-15T11:00"))?;
        update(e, &old, |c| (c.title, c.repeat) = (Some("Tonne".into()), "weekly".into()))
    });
    assert_eq!((f.get(&new).next, f.get(&old).name), (Some(berlin("2027-01-15T11:00")), "Tonne".into()));
    let mut shown = done(&f, &draft);
    shown.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(shown, [("Oma".to_string(), Kind::Added), ("Tonne".into(), CHANGED)]);
    assert_eq!(say_no(&f, &draft), []);
    assert_eq!((f.get(&new).next, f.get(&old).content.repeat), (Some(berlin("2027-01-15T11:00")), "weekly".into()));
    f.ws.undo(&draft.step_id).unwrap();
    assert_eq!(f.all().iter().map(|r| (r.name.as_str(), r.content.repeat.as_str())).collect::<Vec<_>>(), [("Müll", "daily")]);
}

/// A list that only the draft has: until the yes the reminder is called like it, and after a no too. It never points at
/// something that is not there.
#[test]
fn what_only_the_draft_has_comes_with_the_yes() {
    for before_the_draft in [true, false] {
        for yes in [true, false] {
            let f = on_disk();
            let step = f.ws.begin_step(Origin::Agent, None, "").unwrap();
            let make = |e: &mut Edit| list(e, "Urlaub");
            let remind = |e: &mut Edit, list: &str| create(e, &about(About::List(list.into()), "2027-01-15T10:00"));
            let (holiday, id, draft) = if before_the_draft {
                let holiday = f.ws.try_edit(&step, make).unwrap();
                let id = f.ws.try_edit(&step, |e| remind(e, &holiday)).unwrap();
                (holiday, id, f.ws.begin_draft(&step, None).unwrap())
            } else {
                let draft = f.ws.begin_draft(&step, None).unwrap();
                let holiday = in_draft(&f, &draft, make);
                let id = at_once(&f, &draft, |e| remind(e, &holiday));
                (holiday, id, draft)
            };
            let there = f.get(&id);
            assert_eq!((there.name.as_str(), &there.content.about, there.next), ("Urlaub", &None, Some(berlin("2027-01-15T10:00"))));
            let [change] = &opened(&f, &draft).diff().unwrap().done[..] else { panic!("not one") };
            assert_eq!((change.title.as_str(), &change.path[..]), ("Urlaub", &["Urlaub".to_string()][..]));
            // put off meanwhile, which the yes must not undo
            f.change(|e| snooze(e, &id, berlin("2027-01-15T12:00")));
            if yes {
                say_yes(&f, &draft);
            } else {
                say_no(&f, &draft);
            }
            let after = f.get(&id);
            assert_eq!((after.name.as_str(), after.next), ("Urlaub", Some(berlin("2027-01-15T12:00"))));
            assert_eq!(after.content.about, yes.then(|| About::List(holiday.clone())));
            assert_eq!(after.content.title.is_none(), yes, "it takes part in a new name of the list again");
        }
    }
}

/// Half an hour before something is due that is due only in the draft.
#[test]
fn a_time_that_counts_from_the_draft_is_a_fixed_one_until_the_yes() {
    for yes in [true, false] {
        let f = on_disk();
        let item = f.item("Keller", "2027-01-16T18:00");
        let ((), draft) = building(&f, nothing);
        in_draft(&f, &draft, |e| item::update(e, &item, |c| c.due = due_at("2027-01-17T10:00")));
        let id = at_once(&f, &draft, |e| create(e, &before(&item, 30)));
        let there = f.get(&id);
        assert_eq!(there.content.about, Some(About::Item(item.clone())));
        assert_eq!(there.content.when, When::At { date: "2027-01-17".into(), time: "09:30".into(), zone: BERLIN.into() });
        assert_eq!(f.next(&id), open("2027-01-17T09:30"));
        if yes {
            say_yes(&f, &draft);
            f.set_due(&item, due_at("2027-01-18T10:00"));
            assert_eq!(f.next(&id), open("2027-01-18T09:30"));
        } else {
            say_no(&f, &draft);
            f.set_due(&item, due_at("2027-01-18T10:00"));
            assert_eq!(f.next(&id), open("2027-01-17T09:30"));
        }
    }
}

/// It rang at the fixed time, so it does not ring again when the yes makes that count from the item.
#[test]
fn a_yes_after_it_rang_does_not_ring_again() {
    let f = on_disk();
    let ((), draft) = building(&f, nothing);
    let holiday = in_draft(&f, &draft, |e| list(e, "Urlaub"));
    let item = in_draft(&f, &draft, |e| {
        item::create(e, Target::List(&holiday), &lists::Content { due: due_at("2027-01-15T10:00"), ..lists::Content::titled("Koffer") })
    });
    let id = at_once(&f, &draft, |e| create(e, &before(&item, 30)));
    assert_eq!((f.get(&id).name, f.rings(&id)), ("Koffer".into(), None));
    say_yes(&f, &draft);
    assert_eq!((f.next(&id), f.get(&id).content), (OVER, before(&item, 30)));
}

/// To rename a reminder whose item is moved in the draft does not move the reminder.
#[test]
fn what_follows_from_the_draft_waits_with_it() {
    for before_the_draft in [true, false] {
        let f = on_disk();
        let item = f.item("Keller", "2027-01-16T18:00");
        let id = f.create(before(&item, 30));
        let step = f.ws.begin_step(Origin::Agent, None, "").unwrap();
        let postpone = |e: &mut Edit| item::update(e, &item, |c| c.due = due_at("2027-01-17T10:00"));
        let rename = |e: &mut Edit| update(e, &id, |c| c.title = Some("Licht".into()));
        let draft = if before_the_draft {
            f.ws.try_edit(&step, postpone).unwrap();
            f.ws.try_edit(&step, rename).unwrap();
            f.ws.begin_draft(&step, None).unwrap()
        } else {
            let draft = f.ws.begin_draft(&step, None).unwrap();
            in_draft(&f, &draft, postpone);
            at_once(&f, &draft, rename);
            draft
        };
        assert_eq!((f.get(&id).name, f.next(&id)), ("Licht".into(), open("2027-01-16T17:30")));
        assert_eq!(f.get(&id).content.when, When::BeforeDue { minutes: 30 });
        say_yes(&f, &draft);
        assert_eq!((f.get(&id).name, f.next(&id)), ("Licht".into(), open("2027-01-17T09:30")));
    }
}

/// The item is done in the draft only, so its reminder still rings until the yes.
#[test]
fn an_item_done_in_the_draft_silences_nothing_yet() {
    let f = on_disk();
    let item = f.item("Keller", "2027-01-16T18:00");
    let ((), draft) = building(&f, nothing);
    let id = at_once(&f, &draft, |e| create(e, &before(&item, 30)));
    in_draft(&f, &draft, |e| item::complete(e, &item));
    at_once(&f, &draft, |e| update(e, &id, |c| c.title = Some("Licht".into())));
    assert_eq!(f.next(&id), open("2027-01-16T17:30"));
    say_yes(&f, &draft);
    assert_eq!((f.get(&id).name, f.next(&id)), ("Licht".into(), HELD));
}

#[test]
fn deleting_one_waits_for_the_yes() {
    let f = on_disk();
    let (old, (new, draft)) = (f.at("2027-01-15T18:00", "daily"), building(&f, |e| create(e, &at_time("Oma", "2027-01-15T10:00"))));
    for id in [&old, &new] {
        let refused = f.ws.try_edit_at_once(&draft.step_id, |e| delete(e, id));
        assert!(matches!(refused, Err(Error::Store(StoreError::Draft(DraftFault::Needed)))), "{refused:?}");
        in_draft(&f, &draft, |e| delete(e, id));
    }
    let shown = opened(&f, &draft);
    let mut rows: Vec<_> = shown.diff().unwrap().rows.into_iter().map(|row| (row.title, row.kind)).collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(rows, [("Müll".to_string(), Kind::Removed), ("Oma".into(), Kind::Removed)]);
    assert_eq!((shown.diff().unwrap().done, shown.diff().unwrap().counts[&Table::Reminder].removed), (vec![], 2));
    assert_eq!(shown.deletions().unwrap().len(), 2, "the yes has to name both");
    assert_eq!((f.next(&old), f.next(&new)), (open("2027-01-15T18:00"), open("2027-01-15T10:00")));
    say_yes(&f, &draft);
    assert_eq!(f.all(), []);
    f.ws.undo(&draft.step_id).unwrap();
    assert_eq!(f.all().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Müll"]);
}

/// The person has deleted it while the draft was open. That stays so, and is no conflict.
#[test]
fn one_the_person_deleted_does_not_come_back() {
    let f = on_disk();
    let ((), draft) = building(&f, nothing);
    let holiday = in_draft(&f, &draft, |e| list(e, "Urlaub"));
    let id = at_once(&f, &draft, |e| create(e, &about(About::List(holiday.clone()), "2027-01-15T10:00")));
    f.change(|e| delete(e, &id));
    assert_eq!(done(&f, &draft), []);
    // also when the draft has it at that time already
    for at in ["2027-01-15T12:00", "2027-01-15T10:00"] {
        let gone = f.ws.try_edit_at_once(&draft.step_id, |e| update(e, &id, |c| c.when = at_time("", at).when.clone()));
        assert!(matches!(gone, Err(Error::Refused(Refusal::NotFound { .. }))), "{gone:?}");
    }
    say_yes(&f, &draft);
    assert_eq!(f.all(), []);
    assert_eq!(f.look(|r| lists::list::find(r, "Urlaub")).map(|list| list.id), Some(holiday));
}

/// "At ten", then the person moves it to eleven by hand, then "no, ten after all": in the draft it never was at another time.
#[test]
fn what_is_set_again_counts_against_what_the_person_did() {
    let f = on_disk();
    let old = f.at("2027-01-15T18:00", "");
    let (id, draft) = building(&f, |e| create(e, &at_time("Oma", "2027-01-15T10:00")));
    let ten = |e: &mut Edit| update(e, &id, |c| (c.title, c.when) = (Some("Oma".into()), at_time("", "2027-01-15T10:00").when));
    f.change(|e| update(e, &id, |c| (c.title, c.when) = (Some("Opa".into()), at_time("", "2027-01-15T11:00").when)));
    // what is not said stays as the person has made it
    at_once(&f, &draft, |e| update(e, &id, |c| c.repeat = "daily".into()));
    assert_eq!((f.get(&id).name, f.next(&id)), ("Opa".into(), open("2027-01-15T11:00")));
    at_once(&f, &draft, ten);
    assert_eq!((f.get(&id).name, f.next(&id)), ("Oma".into(), open("2027-01-15T10:00")));

    // put off, done by hand, and put off to the same time again; also one that the draft was copied with
    for id in [&id, &old] {
        let later = |e: &mut Edit| snooze(e, id, berlin("2027-01-15T12:00"));
        at_once(&f, &draft, later);
        f.change(|e| update(e, id, |c| c.repeat = String::new()));
        f.change(|e| super::done(e, id));
        assert_eq!(f.next(id), OVER);
        at_once(&f, &draft, later);
        assert_eq!(f.get(id).next, Some(berlin("2027-01-15T12:00")));
    }
    say_yes(&f, &draft);
    for id in [&id, &old] {
        assert_eq!((f.get(id).next, f.get(id).content.repeat), (Some(berlin("2027-01-15T12:00")), String::new()));
    }
}

/// Something set in the draft alone, together with an item, waits. Said again by itself, it does not wait any more.
#[test]
fn what_waits_in_the_draft_counts_once_it_is_said_by_itself() {
    let f = on_disk();
    let (daily, late) = (f.at("2027-01-15T10:00", ""), f.at("2027-01-15T10:00", ""));
    let ((), draft) = building(&f, nothing);
    let repeat = |e: &mut Edit| update(e, &daily, |c| c.repeat = "daily".into());
    let put_off = |e: &mut Edit| snooze(e, &late, berlin("2027-01-15T12:00"));
    in_draft(&f, &draft, |e| repeat(e).and_then(|()| put_off(e)));
    assert_eq!((f.get(&daily).content.repeat, f.get(&late).next), (String::new(), Some(berlin("2027-01-15T10:00"))));
    at_once(&f, &draft, repeat);
    at_once(&f, &draft, put_off);
    assert_eq!((f.get(&daily).content.repeat, f.get(&late).next), ("daily".into(), Some(berlin("2027-01-15T12:00"))));
    assert_eq!(opened(&f, &draft).diff().unwrap().rows, []);
}

/// The person gives a reminder a name or a time of its own while the workspace lacks what it is about. The yes brings that
/// and nothing else.
#[test]
fn the_yes_keeps_what_the_person_did_and_adds_what_it_is_about() {
    let change: [fn(&mut Content); 3] = [|c| c.title = Some("Packen".into()), |c| c.when = at_time("", "2027-01-15T11:00").when, |c| c.repeat = "daily".into()];
    for (n, by_hand) in change.into_iter().enumerate() {
        let f = on_disk();
        let item = f.item("Keller", "2027-01-16T18:00");
        let ((), draft) = building(&f, nothing);
        let holiday = in_draft(&f, &draft, |e| list(e, "Urlaub"));
        in_draft(&f, &draft, |e| item::update(e, &item, |c| c.due = due_at("2027-01-17T10:00")));
        let ids = [about(About::List(holiday.clone()), "2027-01-15T10:00"), before(&item, 30)].map(|c| at_once(&f, &draft, |e| create(e, &c)));
        ids.iter().for_each(|id| f.change(|e| update(e, id, by_hand)));
        let there = ids.each_ref().map(|id| f.get(id));
        // one more word of the step does not take it back
        ids.iter().for_each(|id| at_once(&f, &draft, |e| update(e, id, |_| {})));
        assert_eq!(ids.each_ref().map(|id| f.get(id)), there, "{n}");
        assert_eq!(opened(&f, &draft).diff().unwrap().counts.get(&Table::Reminder), None, "{n}: nothing to hear before the yes");
        say_yes(&f, &draft);
        for (id, (there, about)) in ids.iter().zip(there.into_iter().zip([About::List(holiday), About::Item(item.clone())])) {
            let after = f.get(id);
            assert_eq!((after.next, after.content.about), (there.next, Some(about)), "{n}");
            match n {
                0 => assert_eq!(after.name, "Packen"),
                _ => assert_eq!(after.content.title, None, "{n}: it is called like what it is about"),
            }
        }
        let counts = matches!(f.get(&ids[1]).content.when, When::BeforeDue { .. });
        assert_eq!(counts, n == 0, "{n}: a time of its own does not count from the item");
    }
}

/// What a yes adds to a reminder that stands already is in the preview, too.
#[test]
fn a_further_change_in_the_draft_is_shown() {
    let f = on_disk();
    let (id, draft) = building(&f, |e| create(e, &at_time("Oma", "2027-01-15T10:00")));
    assert_eq!(opened(&f, &draft).diff().unwrap().rows, []);
    in_draft(&f, &draft, |e| update(e, &id, |c| c.repeat = "daily".into()));
    let diff = opened(&f, &draft).diff().unwrap();
    assert_eq!((diff.rows.len(), diff.done.len(), diff.done[0].now.contains_key("state")), (1, 1, false));
    say_yes(&f, &draft);
    assert_eq!(f.get(&id).content.repeat, "daily");
}

/// Nothing but reminders goes past the preview, nothing goes past one that is waiting, and what fails leaves no trace in
/// either file.
#[test]
fn only_reminders_and_only_while_it_is_built() {
    let f = on_disk();
    let item = f.item("Keller", "2027-01-16T18:00");
    let ((), draft) = building(&f, nothing);
    let refused = f.ws.try_edit_at_once(&draft.step_id, |e| {
        create(e, &before(&item, 30))?;
        item::complete(e, &item)
    });
    assert!(matches!(refused, Err(Error::Store(StoreError::Draft(DraftFault::Needed)))), "{refused:?}");
    let past = f.ws.try_edit_at_once(&draft.step_id, |e| create(e, &at_time("Oma", "2027-01-15T08:00")));
    assert!(matches!(past, Err(Error::Refused(Refusal::Past { .. }))), "{past:?}");
    assert_eq!((f.all(), opened(&f, &draft).try_read(all).unwrap()), (vec![], vec![]));
    f.ws.freeze_draft(&draft.id).unwrap();
    let waits = f.ws.try_edit_at_once(&draft.step_id, |e| create(e, &at_time("Oma", "2027-01-15T10:00")));
    assert!(matches!(waits, Err(Error::Store(StoreError::Draft(DraftFault::State)))), "{waits:?}");
    assert_eq!((f.all(), opened(&f, &draft).try_read(all).unwrap()), (vec![], vec![]));
    f.ws.resume_draft(&draft.id).unwrap();
    let id = at_once(&f, &draft, |e| create(e, &at_time("Oma", "2027-01-15T10:00")));
    // another step has nothing to do with the draft
    f.change(|e| update(e, &id, |c| c.title = Some("Opa".into())));
    assert_eq!(f.get(&id).name, "Opa");
}

/// Without a draft it is an edit like others, and has no limit either.
#[test]
fn many_reminders_need_no_draft() {
    let f = on_disk();
    let own: Vec<String> = (0..5).map(|_| f.at("2027-01-16T18:00", "")).collect();
    let step = f.ws.begin_step(Origin::Agent, None, "").unwrap();
    f.ws.try_edit_at_once(&step, |e| own.iter().try_for_each(|id| update(e, id, |c| c.title = Some("x".into())))).unwrap();
    assert!(f.all().iter().all(|reminder| reminder.name == "x"));
}

/// The columns of what was put off say until when.
#[test]
fn the_preview_says_until_when_one_was_put_off() {
    let f = on_disk();
    let id = f.at("2027-01-15T18:00", "");
    let ((), draft) = building(&f, nothing);
    at_once(&f, &draft, |e| snooze(e, &id, berlin("2027-01-15T12:00")));
    let [change] = &opened(&f, &draft).diff().unwrap().done[..] else { panic!("not one") };
    assert_eq!((change.kind.clone(), &change.was["snoozed_until"], &change.now["snoozed_until"]), (CHANGED, &json!(null), &json!(berlin("2027-01-15T12:00"))));
}
