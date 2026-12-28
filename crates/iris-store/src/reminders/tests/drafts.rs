//! Reminders beside a draft and in one: they go on ringing while the person looks at a preview, and the yes, the no and the
//! end without either leave them in line with their items.

use super::random::{self, change, check, everything, same, Dice};
use super::*;
use crate::notes::{self, note};
use crate::workspace::{Draft, DraftFault, DraftState, Kind, Named, OpenDraft, Problem, Reason, Table};
use std::collections::BTreeSet;

const RANDOM_DRAFTS: u64 = 120;

/// A preview for a step that did `first` before it and `change` in it.
fn previewed(f: &Fixture, first: impl FnOnce(&mut Edit) -> Result<()>, change: impl FnOnce(&mut Edit) -> Result<()>) -> Draft {
    let step = f.ws.begin_step(Origin::Agent, None, "ordnen").unwrap();
    f.ws.try_edit(&step, first).unwrap();
    let draft = f.ws.begin_draft(&step, None).unwrap();
    f.ws.open_draft(&draft.id).unwrap().try_edit(change).unwrap();
    f.now.fetch_add(1_000, Ordering::Relaxed);
    f.ws.freeze_draft(&draft.id).unwrap()
}

/// The yes, as its own error.
fn commit(f: &Fixture, draft: &Draft) -> std::result::Result<bool, crate::workspace::Error> {
    f.ws.commit_draft(&draft.id, draft.revision)
}

fn nothing(_: &mut Edit) -> Result<()> {
    Ok(())
}

fn retitle(id: &str, title: &'static str) -> impl FnOnce(&mut Edit) -> Result<()> {
    let id = id.to_string();
    move |e| update(e, &id, |c| c.title = Some(title.into()))
}

fn drafted(f: &Fixture, change: impl FnOnce(&mut Edit) -> Result<()>) -> OpenDraft {
    let step = f.ws.begin_step(Origin::Agent, None, "").unwrap();
    let draft = f.ws.begin_draft(&step, None).unwrap();
    let open = f.ws.open_draft(&draft.id).unwrap();
    open.try_edit(change).unwrap();
    open
}

#[test]
fn a_preview_silences_nothing_and_ringing_is_no_conflict() {
    let f = on_disk();
    let (daily, once) = (f.at("2027-01-15T18:00", "daily"), f.at("2027-01-15T19:00", ""));
    let draft = previewed(&f, nothing, |e| retitle(&daily, "Tonne")(e).and(retitle(&once, "Oma")(e)));
    assert_eq!(f.rings(&daily).as_deref(), Some("2027-01-16T18:00:00"));
    assert_eq!(f.rings(&once), None);
    assert_eq!(f.ws.draft().unwrap().unwrap().state, DraftState::Previewing);
    assert!(commit(&f, &draft).unwrap());
    // the words are those of the draft, and what rang does not ring again
    assert_eq!((f.get(&daily).name, f.next(&daily)), ("Tonne".into(), open("2027-01-16T18:00")));
    assert_eq!((f.get(&once).name, f.next(&once)), ("Oma".into(), OVER));
    f.ws.undo(&draft.step_id).unwrap();
    assert_eq!((f.get(&daily).name, f.next(&daily)), ("Müll".into(), open("2027-01-16T18:00")));
}

#[test]
fn a_time_changed_in_the_draft_is_planned_from_the_yes_on() {
    let f = on_disk();
    let id = f.at("2027-01-15T18:00", "daily");
    let draft = previewed(&f, nothing, |e| {
        update(e, &id, |c| c.when = When::At { date: "2027-01-15".into(), time: "20:00".into(), zone: BERLIN.into() })
    });
    f.rings(&id);
    f.set("2027-01-17T21:00");
    commit(&f, &draft).unwrap();
    assert_eq!(f.next(&id), open("2027-01-18T20:00"));
}

#[test]
fn an_item_ticked_beside_the_draft_keeps_its_new_reminder_quiet() {
    let f = on_disk();
    let item = f.item("Keller", "2027-01-16T18:00");
    let mut id = String::new();
    let draft = previewed(&f, nothing, |e| {
        id = create(e, &before(&item, 30))?;
        Ok(())
    });
    f.change(|e| item::complete(e, &item));
    commit(&f, &draft).unwrap();
    assert_eq!(f.next(&id), HELD);
    f.change(|e| item::reopen(e, &item));
    assert_eq!(f.next(&id), open("2027-01-16T17:30"));
}

/// The due time moves by hand while a reminder that counts from it is only in the draft.
#[test]
fn a_due_time_moved_beside_the_draft_counts() {
    let f = on_disk();
    let item = f.item("Keller", "2027-01-16T18:00");
    let mut id = String::new();
    let draft = previewed(&f, nothing, |e| {
        id = create(e, &before(&item, 30))?;
        Ok(())
    });
    f.set_due(&item, due_at("2027-01-17T10:00"));
    commit(&f, &draft).unwrap();
    assert_eq!(f.next(&id), open("2027-01-17T09:30"));
}

/// One hand takes the due time away, the other adds a reminder that counts from it: the yes is refused, and names the
/// reminder.
#[test]
fn a_due_time_that_is_gone_stands_in_the_way() {
    type Hand<'a> = &'a dyn Fn(&mut Edit, &str) -> Result<()>;
    let remind: Hand = &|e, item| create(e, &before(item, 30)).map(drop);
    let no_time: Hand = &|e, item| item::update(e, item, |c| c.due = None);
    for (in_draft, by_hand) in [(remind, no_time), (no_time, remind)] {
        let f = on_disk();
        let item = f.item("Keller", "2027-01-16T18:00");
        let draft = previewed(&f, nothing, |e| in_draft(e, &item));
        f.change(|e| by_hand(e, &item));
        let before = f.all();
        match commit(&f, &draft) {
            Err(crate::workspace::Error::Draft(DraftFault::Conflicts { rows, total: 1 })) => {
                let [Problem { table: Table::Reminder, name, reason: Reason::NoDueTime, .. }] = &rows[..] else { panic!("{rows:?}") };
                assert_eq!(name, "Keller");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(f.all(), before);
        assert_eq!(f.ws.draft().unwrap(), Some(draft));
    }
}

/// "Remind me, and tidy up": the reminder was there before the draft, and stays when that ends without a yes. A time that
/// has passed meanwhile rings late.
#[test]
fn a_draft_that_is_given_up_leaves_the_reminders() {
    let f = on_disk();
    let keller = f.item("Keller", "2027-01-16T18:00");
    let mut ids = Vec::new();
    let first = |e: &mut Edit| {
        ids.push(create(e, &at_time("Oma", "2027-01-15T10:00"))?);
        ids.push(create(e, &before(&keller, 30))?);
        Ok(())
    };
    let draft = previewed(&f, first, |e| note::create(e, None, "neu", "").map(drop));
    assert_eq!((f.next(&ids[0]), f.next(&ids[1])), (open("2027-01-15T10:00"), open("2027-01-16T17:30")), "they do not wait");
    f.set("2027-01-15T12:00");
    f.change(|e| item::complete(e, &keller));
    let back = f.ws.abort_draft(&draft.id).unwrap();
    let names = |named: &[Named]| named.iter().map(|named| named.name.clone()).collect::<Vec<_>>();
    assert_eq!((names(&back.back), names(&back.missing)), (vec![], vec![]), "nothing was away");
    assert_eq!((f.next(&ids[0]), f.next(&ids[1])), (open("2027-01-15T10:00"), HELD));
    assert_eq!(f.rings(&ids[0]), None);
}

/// The person takes the due time from an item, and with it goes the reminder that the step had set. That is their word,
/// whatever becomes of the draft.
#[test]
fn what_went_by_hand_does_not_come_back() {
    for yes in [true, false] {
        let f = on_disk();
        let (keller, garage) = (f.item("Keller", "2027-01-16T18:00"), f.item("Garage", "2027-01-16T18:00"));
        let first = |e: &mut Edit| [&keller, &garage].iter().try_for_each(|item| create(e, &before(item, 30)).map(drop));
        let draft = previewed(&f, first, nothing);
        f.set_due(&keller, None);
        if yes {
            commit(&f, &draft).unwrap();
        } else {
            let back = f.ws.abort_draft(&draft.id).unwrap();
            assert_eq!((back.back, back.missing), (vec![], vec![]));
        }
        assert_eq!(f.all().iter().map(|reminder| reminder.name.as_str()).collect::<Vec<_>>(), ["Garage"]);
    }
}

/// The step took the due time off an item, the draft took that back, and the person has put a reminder on it since. The
/// change of the item stays away, not the reminder.
#[test]
fn the_reminder_of_the_person_outweighs_what_comes_back() {
    let f = on_disk();
    let item = f.item("Keller", "2027-01-16T18:00");
    let draft = previewed(&f, |e| item::update(e, &item, |c| c.due = None), nothing);
    let id = f.create(before(&item, 30));
    let back = f.ws.abort_draft(&draft.id).unwrap();
    assert_eq!((back.back.len(), back.missing.iter().map(|named| named.name.as_str()).collect::<Vec<_>>()), (0, vec!["Keller"]));
    assert_eq!(f.next(&id), open("2027-01-16T17:30"));
}

#[test]
fn a_reminder_stands_under_what_it_is_about() {
    let f = on_disk();
    let (keller, garage) = (f.item("Keller", "2027-01-16T18:00"), f.item("Garage", "2027-01-16T18:00"));
    let (alone, quiet, goes) = (f.at("2027-01-15T18:00", ""), f.create(before(&keller, 60)), f.create(before(&garage, 5)));
    let mut new = String::new();
    let open = drafted(&f, |e| {
        item::update(e, &keller, |c| c.title = "Dach".into())?;
        // another due time moves its reminder, which is no change of the reminder
        item::update(e, &keller, |c| c.due = due_at("2027-01-17T18:00"))?;
        new = create(e, &before(&keller, 30))?;
        item::delete(e, &[&garage], false)?;
        delete(e, &alone)
    });
    let diff = open.diff().unwrap();
    let rows: Vec<_> = diff.rows.iter().map(|row| (row.id.as_str(), row.title.as_str(), &row.kind, &row.path[..])).collect();
    let changed = Kind::Kept { changed: true, moved: false };
    let (house, roof) = (["Haus".to_string()], ["Haus".to_string(), "Dach".to_string()]);
    let expected: [(&str, &str, &Kind, &[String]); 4] =
        [(&keller, "Dach", &changed, &house), (&new, "Dach", &Kind::Added, &roof), (&garage, "Garage", &Kind::Removed, &house), (&alone, "Müll", &Kind::Removed, &[])];
    assert_eq!(rows, expected);
    let of = diff.counts[&Table::Reminder];
    // the one that goes with its item is neither listed nor there any more
    assert_eq!((of.added, of.removed, of.changed, of.unchanged), (1, 1, 0, 1));
    assert!(!rows.iter().any(|row| row.0 == goes || row.0 == quiet));
    let gone: BTreeSet<_> = open.deletions().unwrap().into_iter().map(|named| named.name).collect();
    assert_eq!(gone, BTreeSet::from(["Garage".to_string(), "Müll".into()]));
}

#[test]
fn a_changed_reminder_shows_what_the_person_set() {
    let f = on_disk();
    let id = f.at("2027-01-15T18:00", "daily");
    let open = drafted(&f, |e| {
        snooze(e, &id, berlin("2027-01-15T12:00"))?;
        update(e, &id, |c| (c.repeat, c.title) = ("weekly".into(), Some("Tonne".into())))
    });
    let [row] = &open.diff().unwrap().rows[..] else { panic!("more than one row") };
    assert_eq!(row.was.keys().map(String::as_str).collect::<BTreeSet<_>>(), BTreeSet::from(["repeat", "title"]));
    assert_eq!((row.now["repeat"].as_str(), row.now["title"].as_str()), (Some("weekly"), Some("Tonne")));

    // how far it has come is nothing to look at
    let f = on_disk();
    let id = f.at("2027-01-15T18:00", "daily");
    assert_eq!(drafted(&f, |e| done(e, &id)).diff().unwrap().rows, []);
}

#[test]
fn merged_notes_bring_their_reminders_along_with_their_names() {
    let f = on_disk();
    let (into, from) = f.change(|e| Ok((note::create(e, None, "Reise", "")?, note::create(e, None, "Packen", "Zelt")?)));
    let about = |id: &str, title: Option<&str>| Content { about: Some(About::Note(id.into())), title: title.map(Into::into), ..at_time("", "2027-01-15T18:00") };
    let (plain, own) = (f.create(about(&from, None)), f.create(about(&from, Some("Zug"))));
    f.change(|e| snooze(e, &plain, berlin("2027-01-15T20:00")));
    let draft = previewed(&f, nothing, |e| notes::merge(e, &[&from], &into));
    assert_eq!(f.ws.open_draft(&draft.id).unwrap().deletions().unwrap(), []);
    commit(&f, &draft).unwrap();
    for (id, name, at) in [(&plain, "Packen", "2027-01-15T20:00"), (&own, "Zug", "2027-01-15T18:00")] {
        let reminder = f.get(id);
        assert_eq!((reminder.name.as_str(), &reminder.content.about), (name, &Some(About::Note(into.clone()))));
        assert_eq!(reminder.next, Some(berlin(at)));
    }
    f.ws.undo(&draft.step_id).unwrap();
    assert_eq!((f.get(&plain).content.about, f.get(&plain).content.title), (Some(About::Note(from)), None));
}

#[test]
fn only_a_deleted_reminder_needs_a_preview() {
    let f = on_disk();
    let items: Vec<String> = ["a", "b", "c"].iter().map(|title| f.item(title, "2027-01-16T18:00")).collect();
    let own: Vec<String> = (0..4).map(|_| f.at("2027-01-16T18:00", "")).collect();
    f.create(before(&items[2], 30));
    let step = f.ws.begin_step(Origin::Agent, None, "").unwrap();
    f.ws.try_edit_directly(&step, |e| {
        items[..2].iter().try_for_each(|id| item::update(e, id, |c| c.due = due_at("2027-01-17T18:00")))?;
        create(e, &before(&items[0], 5))?;
        snooze(e, &own[0], berlin("2027-01-15T12:00"))?;
        own.iter().try_for_each(|id| update(e, id, |c| c.title = Some("x".into())))
    })
    .unwrap();
    // the third row is the item, its reminder goes along
    f.ws.try_edit_directly(&step, |e| item::delete(e, &[&items[2]], false).map(drop)).unwrap();
    let fourth = f.ws.try_edit_directly(&step, |e| delete(e, &own[0]));
    assert!(matches!(fourth, Err(Error::Store(crate::workspace::Error::Draft(DraftFault::Needed)))), "{fourth:?}");
}

/// Up to `count` random changes with `edit`. Many are refused.
fn some(dice: &mut Dice, count: usize, edit: impl Fn(&mut Dice) -> Result<()>) {
    for _ in 0..dice.roll(count + 1) {
        match edit(dice) {
            Ok(()) | Err(Error::Refused(_)) => {}
            Err(error) => panic!("{error:?}"),
        }
    }
}

/// A change of the step while it has a draft: that of a reminder at once, the rest in the draft alone.
fn go_on(f: &Fixture, draft: &Draft, dice: &mut Dice) -> Result<()> {
    let start = dice.0;
    if dice.roll(3) > 0 {
        let from = dice.0;
        let out = f.ws.try_edit_at_once(&draft.step_id, |e| {
            dice.0 = from;
            change(e, dice)
        });
        if !matches!(out, Err(Error::Store(crate::workspace::Error::Draft(DraftFault::Needed)))) {
            // one that the person has deleted since
            return if matches!(out, Err(Error::Store(crate::workspace::Error::Refused(_)))) { Ok(()) } else { out };
        }
    }
    dice.0 = start;
    dice.roll(3);
    f.ws.open_draft(&draft.id).unwrap().try_edit(|e| change(e, dice))
}

/// The step sets a reminder to what the draft has of it already. In the workspace it is so afterwards, whatever the person
/// has made of it. Returns whether that was something else.
fn say_again(f: &Fixture, draft: &Draft, dice: &mut Dice, at: &str) -> bool {
    let known = f.ws.open_draft(&draft.id).unwrap().try_read(all).unwrap();
    let Some(id) = dice.pick(&f.all()).map(|there| there.id) else { return false };
    let Some(content) = known.into_iter().find(|one| one.id == id).map(|one| one.content) else { return false };
    let (now, tomorrow) = (f.now.load(Ordering::Relaxed), at_time("", "2027-02-20T10:00").when);
    let past = matches!(&content.when, When::At { date, time, .. } if content.repeat.is_empty() && berlin(&format!("{date}T{time}")) <= now);
    let wanted = Content { when: if past { tomorrow } else { content.when.clone() }, ..content };
    let there = f.get(&id).content;
    match f.ws.try_edit_at_once(&draft.step_id, |e| update(e, &id, |c| *c = wanted.clone())) {
        Ok(()) => {
            let after = f.get(&id).content;
            assert_eq!(after.repeat, wanted.repeat, "{at}");
            assert!(wanted.title.is_none() || after.title == wanted.title, "{at}: {after:?}");
            assert!(!matches!(wanted.when, When::At { .. }) || after.when == wanted.when, "{at}: {after:?} instead of {wanted:?}");
            after != there
        }
        Err(Error::Refused(_)) => false,
        Err(error) => panic!("{at}: {error:?}"),
    }
}

/// The rows of the items alone.
fn items(rows: &[crate::workspace::Row]) -> Vec<crate::workspace::Row> {
    rows.iter().filter(|row| !row.contains_key("next_at")).cloned().collect()
}

/// Alone a draft lands as it was shown, and after a no only its reminders are there. Beside a person who changes the same
/// few things, and a clock that rings, it lands or is refused, or is given up; whatever comes of it, every reminder fits
/// its item.
#[test]
fn random_drafts_leave_every_reminder_in_line() {
    let (mut alone, mut beside, mut refused, mut left, mut back, mut again) = (0, 0, 0, 0, 0, 0);
    for seed in 1..=RANDOM_DRAFTS {
        let at = format!("seed {seed}");
        let f = on_disk();
        let mut dice = Dice(seed);
        for title in ["a", "b", "c", "d"] {
            f.item(title, "2027-01-16T18:00");
        }
        f.change(|e| {
            for _ in 0..6 {
                match change(e, &mut dice) {
                    Ok(()) | Err(Error::Refused(_)) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(())
        });
        let start = everything(&f.ws);
        let step = f.ws.begin_step(Origin::Agent, None, "").unwrap();
        some(&mut dice, 4, |dice| f.ws.try_edit(&step, |e| change(e, dice)));

        // given up at once, it was as if there had been none
        let before = everything(&f.ws);
        let none = f.ws.begin_draft(&step, None).unwrap();
        same(&items(&everything(&f.ws)), &items(&start), &at);
        check(&f.ws, &at);
        assert_eq!(f.ws.abort_draft(&none.id).unwrap().missing, [], "{at}");
        same(&everything(&f.ws), &before, &at);

        let draft = f.ws.begin_draft(&step, None).unwrap();
        some(&mut dice, 8, |dice| go_on(&f, &draft, dice));
        same(&items(&everything(&f.ws)), &items(&start), &at);
        check(&f.ws, &at);
        for _ in 0..if seed % 3 == 1 { 3 } else { 0 } {
            f.now.fetch_add(dice.roll(3 * 60) as i64 * 60_000 + 1_000, Ordering::Relaxed);
            random::ring(&f);
            some(&mut dice, 3, |dice| f.step(|e| change(e, dice)).1);
            some(&mut dice, 2, |dice| go_on(&f, &draft, dice));
            // often it is so already, which tries nothing
            again += (0..4).filter(|_| say_again(&f, &draft, &mut dice, &at)).count();
            check(&f.ws, &at);
        }
        let shown = f.ws.open_draft(&draft.id).unwrap().try_read(random::rows).unwrap();
        let draft = f.ws.freeze_draft(&draft.id).unwrap();
        if seed % 3 == 0 {
            if seed % 2 == 0 {
                commit(&f, &draft).unwrap();
                same(&everything(&f.ws), &shown, &at);
                alone += 1;
            } else {
                let stands = everything(&f.ws);
                f.ws.reject_draft(&draft.id).unwrap();
                same(&everything(&f.ws), &stands, &at);
                left += usize::from(stands != start);
            }
            check(&f.ws, &at);
            // a step that changed nothing is not kept
            if f.ws.step(&step).is_ok() {
                f.ws.undo(&step).unwrap();
            }
            same(&everything(&f.ws), &start, &at);
        } else {
            for _ in 0..3 {
                f.now.fetch_add(dice.roll(8 * 60) as i64 * 60_000 + 1_000, Ordering::Relaxed);
                random::ring(&f);
                some(&mut dice, 1, |dice| f.step(|e| change(e, dice)).1);
            }
            let now = everything(&f.ws);
            if dice.roll(3) == 0 {
                back += f.ws.abort_draft(&draft.id).unwrap().back.len();
            } else {
                match commit(&f, &draft) {
                    Ok(_) => beside += usize::from(shown != start),
                    Err(crate::workspace::Error::Draft(DraftFault::Conflicts { .. })) => {
                        same(&everything(&f.ws), &now, &at);
                        refused += 1;
                    }
                    Err(error) => panic!("{at}: {error:?}"),
                }
            }
        }
        check(&f.ws, &at);
        random::ring(&f);
    }
    let counts = format!("{alone} alone, {beside} beside, {refused} refused, {left} left, {back} back, {again} said again");
    println!("{counts}");
    assert!(alone > 15 && beside > 15 && refused > 5 && left > 10 && back > 5 && again > 5, "{counts}");
}
