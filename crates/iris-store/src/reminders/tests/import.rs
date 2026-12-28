//! Reminders from before the workspace.

use super::*;
use iris_core::{Entry, EntryKind};

fn old(id: &str, due: Option<&str>, repeat: &str) -> Entry {
    Entry {
        id: id.into(),
        kind: EntryKind::Reminder,
        title: format!("Alt {id}"),
        collection: String::new(),
        due_at: due.map(berlin),
        zone: BERLIN.into(),
        repeat: repeat.into(),
        pending: true,
        created_at: berlin("2027-01-01T08:00"),
        remaining_ms: 0,
        duration_ms: 0,
        sequence: None,
    }
}

fn bring(f: &Fixture, entries: &[(Entry, &str)]) -> usize {
    let old: Vec<Old> = entries.iter().map(|(entry, at_time)| Old { entry, at_time }).collect();
    f.change(|e| import(e, &old, "Erinnerung"))
}

#[test]
fn every_one_that_has_to_ring_comes_along_with_its_very_moment() {
    let f = fixture();
    let mut unknown = old("zone", Some("2027-01-20T08:00"), "daily");
    unknown.zone = "Mars/Olympus".into();
    let mut nameless = old("leer", Some("2027-01-20T08:00"), "");
    nameless.title = " \n ".into();
    let mut long = old("lang", Some("2027-01-20T08:00"), "");
    long.title = "wort ".repeat(200);
    let mut note = old("notiz", Some("2027-01-20T08:00"), "");
    note.kind = EntryKind::Note;
    let entries = [
        (old("einmal", Some("2027-01-15T09:10:45"), ""), "09:10"),
        (old("täglich", Some("2027-01-16T07:00"), "daily"), "07:00"),
        (old("tage", Some("2027-01-18T07:00"), "days:1,3"), ""),
        (old("verpasst", Some("2027-01-14T07:00"), ""), "07:00"),
        (old("kaputt", Some("2027-01-20T08:00"), "days:"), "viertel"),
        (unknown, "08:00"),
        (nameless, ""),
        (long, ""),
        (note, ""),
    ];
    assert_eq!(bring(&f, &entries), 8);
    for (entry, _) in &entries[..8] {
        let reminder = f.get(&entry.id);
        assert_eq!((reminder.state, reminder.next), (State::Open, entry.due_at), "{}", entry.id);
        assert_eq!((reminder.created_at, reminder.modified_at), (entry.created_at, entry.created_at));
    }
    assert_eq!(f.get("einmal").content, at_time("Alt einmal", "2027-01-15T09:10:45"));
    assert_eq!(f.get("kaputt").content.repeat, "");
    assert_eq!(f.get("leer").name, "Erinnerung");
    assert_eq!(f.rings("tage").unwrap(), "2027-01-20T07:00:00");
    assert_eq!(f.rings("zone").unwrap(), "2027-01-21T08:00:00", "in the zone of the phone");
}

#[test]
fn a_second_run_adds_nothing_and_changes_nothing() {
    let f = fixture();
    let entries = [(old("a", Some("2027-01-16T07:00"), "daily"), "07:00"), (old("b", Some("2027-01-17T07:00"), ""), "")];
    assert_eq!(bring(&f, &entries[..1]), 1);
    f.change(|e| update(e, "a", |c| c.title = Some("Neu".into())));
    f.rings("a");
    let before = f.get("a");
    assert_eq!(bring(&f, &entries), 1);
    assert_eq!(f.get("a"), before);
}

#[test]
fn what_has_rung_comes_only_when_it_is_recent() {
    let f = fixture();
    let rang = |id: &str, due: Option<&str>| (Entry { pending: false, ..old(id, due, "") }, "");
    let mut lost = old("ohne", None, "");
    lost.created_at = 0;
    let entries = [rang("neu", Some("2026-12-17T09:00")), rang("alt", Some("2026-12-16T08:59")), (lost, "")];
    f.now.store(berlin("2027-01-15T09:00"), Ordering::Relaxed);
    assert_eq!(bring(&f, &entries), 1);
    assert_eq!(f.next("neu"), OVER);
}

/// The phone was off for months. What nobody has heard yet is not lost for that.
#[test]
fn what_has_still_to_ring_comes_however_late_it_is() {
    let f = fixture();
    assert_eq!(bring(&f, &[(old("still", Some("2026-09-01T09:00"), ""), "")]), 1);
    assert_eq!(f.next("still"), open("2026-09-01T09:00"));
    let due = f.look(|r| due(r, None, None));
    assert_eq!(due.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["still"]);
}

/// It was to ring at 02:30, which the clocks skip on 28 March 2027. In Nuuk they skip the hour before midnight.
#[test]
fn a_skipped_time_is_still_the_wish() {
    let f = fixture();
    f.set("2027-03-27T12:00");
    assert_eq!(bring(&f, &[(old("a", Some("2027-03-28T03:30"), "daily"), "02:30")]), 1);
    assert_eq!(f.get("a").content.when, at_time("", "2027-03-28T02:30").when);
    assert_eq!(f.rings("a").unwrap(), "2027-03-29T02:30:00");
    let nuuk = TimeZone::get("America/Nuuk").unwrap();
    let skipped = nuuk.to_ambiguous_zoned("2027-03-27T23:30".parse::<DateTime>().unwrap()).compatible().unwrap();
    assert_eq!(skipped.datetime().to_string(), "2027-03-28T00:30:00");
    let entry = Entry { zone: "America/Nuuk".into(), due_at: Some(skipped.timestamp().as_millisecond()), ..old("n", None, "weekly") };
    assert_eq!(bring(&f, &[(entry, "23:30")]), 1);
    assert_eq!(f.get("n").content.when, When::At { date: "2027-03-27".into(), time: "23:30".into(), zone: "America/Nuuk".into() });
}
