//! What a reminder says, and what is refused.

use super::*;
use crate::notes::{folder, note};

#[test]
fn it_comes_back_as_it_was_written() {
    let f = fixture();
    let item = f.item("Fenster putzen", "2027-01-20T18:00");
    let list = f.look(|r| item::get(r, &item)).list_id;
    let note = f.change(|e| note::create(e, None, "Rezept", "Mehl"));
    let contents = [
        at_time("Müll", "2027-01-16T07:30"),
        at_time("Herd", "2027-01-15T09:00:45"),
        Content { repeat: "days:1,3".into(), ..at_time("Sport", "2027-01-18T19:00") },
        Content { about: Some(About::List(list)), title: None, ..at_time("", "2027-01-16T10:00") },
        Content { about: Some(About::Note(note)), ..at_time("Backen", "2027-01-16T11:00") },
        before(&item, 30),
        before(&item, 0),
    ];
    let names = ["Müll", "Herd", "Sport", "Haus", "Backen", "Fenster putzen", "Fenster putzen"];
    for (content, name) in contents.into_iter().zip(names) {
        let reminder = f.get(&f.create(content.clone()));
        assert_eq!((reminder.content, reminder.name.as_str(), reminder.state), (content, name, State::Open));
        assert_eq!((reminder.created_at, reminder.modified_at), (f.now.load(Ordering::Relaxed), f.now.load(Ordering::Relaxed)));
    }
}

#[test]
fn what_is_wrong_is_named() {
    let f = fixture();
    let item = f.item("Fenster", "2027-01-20T18:00");
    let undated = f.item("Keller", "2027-01-20T18:00");
    f.set_due(&undated, Some(Due { date: "2027-01-20".into(), time: None }));
    let good = at_time("Müll", "2027-01-16T07:30");
    let when = |date: &str, time: &str, zone: &str| Content::at("x", date, time, zone);
    let cases = [
        (Content { title: Some(" ".into()), ..good.clone() }, "invalid", "title"),
        (Content { title: Some("x".repeat(501)), ..good.clone() }, "invalid", "title"),
        (Content { title: None, ..good.clone() }, "invalid", "title"),
        (Content { repeat: "yearly".into(), ..good.clone() }, "invalid", "repeat"),
        (Content { repeat: "days:8".into(), ..good.clone() }, "invalid", "repeat"),
        (Content { about: Some(About::Item("weg".into())), ..good.clone() }, "not_found", "task_id"),
        (Content { about: Some(About::List("weg".into())), ..good.clone() }, "not_found", "list_id"),
        (Content { about: Some(About::Note("weg".into())), ..good.clone() }, "not_found", "note_id"),
        (when("2027-02-30", "07:30", BERLIN), "invalid", "date"),
        (when("2027-01-16", "25:00", BERLIN), "invalid", "time"),
        (when("2027-01-16", "7:30", BERLIN), "invalid", "time"),
        (when("2027-01-16", "07:30", "Europe/Musterstadt"), "invalid", "zone"),
        (at_time("x", "2027-01-15T09:00"), "past", "time"),
        (at_time("x", "2027-01-14T10:00"), "past", "time"),
        (before("weg", 5), "not_found", "task_id"),
        (before(&undated, 5), "no_due_time", "offset_min"),
        (before(&item, 6 * 24 * 60), "past", "offset_min"),
        (before(&item, -1), "invalid", "offset_min"),
        (before(&item, i64::MIN), "invalid", "offset_min"),
        (Content { about: None, title: Some("x".into()), ..before(&item, 5) }, "invalid", "offset_min"),
        (Content { repeat: "daily".into(), ..before(&item, 5) }, "invalid", "repeat"),
    ];
    for (content, code, field) in cases {
        let refusal = f.refused(|e| create(e, &content));
        assert_eq!((refusal.code(), refusal.field()), (code, field), "{content:?}");
    }
    assert_eq!(f.refused(|e| create(e, &before(&undated, 5))), Refusal::NoDueTime { field: "offset_min".into(), name: "Keller".into() });
    let far = f.item("weit", "2029-01-20T18:00");
    f.create(before(&far, 366 * 24 * 60));
    assert_eq!(f.refused(|e| create(e, &before(&far, 366 * 24 * 60 + 1))).code(), "invalid");
    let id = f.create(good);
    assert_eq!(f.refused(|e| snooze(e, &id, berlin("2027-01-15T09:00"))), Refusal::Past { field: "until".into() });
    for refusal in [f.refused(|e| delete(e, "weg")), f.refused(|e| done(e, "weg")), f.refused(|e| update(e, "weg", |_| ()))] {
        assert_eq!(refusal, Refusal::not_found("id", "weg"));
    }
}

/// How far it has come is for the store alone to say.
#[test]
fn nobody_else_sets_when_it_rings() {
    let f = fixture();
    let id = f.at("2027-01-16T07:30", "");
    for column in ["state", "next_at", "snoozed_until"] {
        let row = crate::rows::columns([(column, 1.into())]);
        let update = f.step(|e| Ok(e.update(Table::Reminder, &id, row.clone())?)).1;
        let insert = f.step(|e| Ok(e.insert(Table::Reminder, row)?)).1;
        for refused in [update.map(drop), insert.map(drop)] {
            assert!(matches!(refused, Err(Error::Store(crate::workspace::Error::Column { .. }))), "{refused:?}");
        }
    }
}

#[test]
fn a_change_of_the_words_leaves_the_time_alone() {
    let f = fixture();
    let id = f.at("2027-01-16T07:30", "daily");
    f.set("2027-01-16T07:00");
    f.change(|e| snooze(e, &id, berlin("2027-01-16T07:10")));
    f.change(|e| update(e, &id, |c| c.title = Some("Papiermüll".into())));
    assert_eq!(f.next(&id), open("2027-01-16T07:10"));
    // on the other hand, another time takes the snooze away
    f.change(|e| update(e, &id, |c| c.when = at_time("", "2027-01-16T20:00").when));
    assert_eq!((f.next(&id), f.get(&id).snoozed_until), (open("2027-01-16T20:00"), None));
    assert_eq!(f.refused(|e| update(e, &id, |c| (c.repeat, c.when) = (String::new(), at_time("", "2027-01-16T06:00").when))).code(), "past");
}

/// One that is over can still be renamed, and rings again with a new time.
#[test]
fn one_that_is_over_can_be_changed() {
    let f = fixture();
    let id = f.at("2027-01-16T07:30", "");
    assert_eq!(f.rings(&id), None);
    f.change(|e| update(e, &id, |c| c.title = Some("Papiermüll".into())));
    assert_eq!(f.next(&id), OVER);
    f.change(|e| update(e, &id, |c| c.when = at_time("", "2027-01-17T07:30").when));
    assert_eq!(f.next(&id), open("2027-01-17T07:30"));
}

#[test]
fn it_goes_with_what_it_is_about() {
    let f = fixture();
    let item = f.item("Fenster", "2027-01-20T18:00");
    let list = f.look(|r| item::get(r, &item)).list_id;
    let folder = f.change(|e| folder::create(e, None, "Küche", Default::default()));
    let note = f.change(|e| note::create(e, Some(&folder), "Rezept", ""));
    f.create(before(&item, 30));
    f.create(Content { about: Some(About::List(list.clone())), ..at_time("L", "2027-01-16T10:00") });
    f.create(Content { about: Some(About::Note(note.clone())), ..at_time("N", "2027-01-16T10:00") });
    let alone = f.at("2027-01-16T07:30", "");
    let before = f.all();
    assert_eq!(f.look(|r| of(r, &About::Item(item.clone()))).len(), 1);
    let (step, out) = f.step(|e| {
        note::delete(e, &note)?;
        lists::list::delete(e, &list, true)
    });
    out.unwrap();
    assert_eq!(f.all().iter().map(|r| &r.id).collect::<Vec<_>>(), [&alone]);
    f.ws.undo(&step).unwrap();
    assert_eq!(f.all(), before);
}
