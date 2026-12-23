use super::*;

fn due(date: &str, time: Option<(&str, &str)>) -> Option<Due> {
    Some(Due { date: date.into(), time: time.map(|(time, zone)| DueTime { time: time.into(), zone: zone.into() }) })
}

/// Whether the only item of a list is overdue at `now` (in UTC) for a person in `zone`, in the list and in all lists.
fn late(due: Option<Due>, now: &str, zone: &str) -> bool {
    let f = fixture();
    let list = f.list("Schule");
    f.change(|e| item::create(e, Target::List(&list), &Content { due, ..Content::titled("Referat") }));
    let (now, zone) = (now.parse().unwrap(), TimeZone::get(zone).unwrap());
    let line = f.look(|r| contents(r, &list, &zone, Some(now))).items.remove(0).overdue;
    assert_eq!(f.look(|r| overview(r, now, &zone)).remove(0).overdue, usize::from(line));
    line
}

const BERLIN: &str = "Europe/Berlin";

#[test]
fn a_time_is_late_right_after_it() {
    let due = due("2026-12-22", Some(("08:00", BERLIN)));
    for (now, expected) in [("2026-12-22T06:59:00Z", false), ("2026-12-22T07:00:00Z", false), ("2026-12-22T07:01:00Z", true)] {
        // wherever the person is by then
        for zone in [BERLIN, "America/New_York", "Pacific/Kiritimati"] {
            assert_eq!(late(due.clone(), now, zone), expected, "{now} {zone}");
        }
    }
}

#[test]
fn a_day_is_late_when_it_is_over_where_the_person_is() {
    let due = due("2026-12-21", None);
    // midnight in Berlin
    assert!(!late(due.clone(), "2026-12-21T22:59:59Z", BERLIN));
    assert!(late(due.clone(), "2026-12-21T23:00:00Z", BERLIN));
    // in New York it is still that day
    assert!(!late(due.clone(), "2026-12-22T04:59:59Z", "America/New_York"));
    assert!(late(due, "2026-12-22T05:00:00Z", "America/New_York"));
    assert!(!late(None, "2026-12-22T05:00:00Z", BERLIN));
}

/// At 3:00 the clocks go back to 2:00, so 2:30 comes twice. The first one counts, as in the order of a list.
#[test]
fn the_hour_that_comes_twice() {
    let due = due("2026-10-25", Some(("02:30", BERLIN)));
    assert!(!late(due.clone(), "2026-10-25T00:29:00Z", BERLIN));
    assert!(late(due.clone(), "2026-10-25T00:31:00Z", BERLIN));
    // 2:15 for the second time
    assert!(late(due, "2026-10-25T01:15:00Z", BERLIN));
    // in spring 2:30 does not come at all, and 3:30 is meant
    let skipped = self::due("2026-03-29", Some(("02:30", BERLIN)));
    assert!(!late(skipped.clone(), "2026-03-29T01:29:00Z", BERLIN));
    assert!(late(skipped, "2026-03-29T01:31:00Z", BERLIN));
}

/// A file from a device with a newer database of zones.
#[test]
fn a_zone_nobody_knows_is_the_one_of_the_person() {
    let there = Due { date: "2026-12-22".into(), time: Some(DueTime { time: "08:00".into(), zone: "Mars/Olympus".into() }) };
    let late = |now: &str| crate::lists::due::overdue(None, Some(&there), &TimeZone::get(BERLIN).unwrap(), now.parse().unwrap());
    assert!(!late("2026-12-22T06:59:00Z"));
    assert!(late("2026-12-22T07:01:00Z"));
}

#[test]
fn open_items_and_subtasks_count() {
    let f = fixture();
    let (school, shopping) = (f.list("Schule"), f.list("Einkauf"));
    let add = |target: Target, title: &str, date: &str| {
        f.change(|e| item::create(e, target, &Content { due: due(date, None), ..Content::titled(title) }))
    };
    let talk = add(Target::List(&school), "Referat", "2026-12-20");
    add(Target::Item(&talk), "Folien", "2026-12-21");
    add(Target::List(&school), "Test", "2026-12-23");
    let done = add(Target::List(&school), "Heft", "2026-12-20");
    f.change(|e| item::complete(e, &done));
    f.item(Target::List(&shopping), "Milch");
    let now = "2026-12-22T12:00:00Z".parse().unwrap();
    let lists = f.look(|r| overview(r, now, &TimeZone::UTC));
    let numbers: Vec<_> = lists.iter().map(|line| (line.list.name.as_str(), line.overdue, line.list.open, line.list.total)).collect();
    assert_eq!(numbers, [("Schule", 2, 3, 4), ("Einkauf", 0, 1, 1)]);
    let late = |now| f.look(|r| contents(r, &school, &TimeZone::UTC, now)).items.iter().map(|line| line.overdue).collect::<Vec<_>>();
    assert_eq!(late(Some(now)), [true, true, false, false]);
    // nobody asked
    assert_eq!(late(None), [false; 4]);
}
