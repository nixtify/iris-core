use super::*;
use crate::tags::{self, Owner};

fn due(date: &str, time: Option<(&str, &str)>) -> Option<Due> {
    Some(Due { date: date.into(), time: time.map(|(time, zone)| DueTime { time: time.into(), zone: zone.into() }) })
}

/// The titles at the top level, in the order `sort` gives for a person in `zone`.
fn sorted(f: &Fixture, list: &str, by: SortBy, desc: bool, zone: &TimeZone) -> Vec<String> {
    f.change(|e| list::set_sort(e, list, Sort { by, desc }));
    f.look(|r| contents(r, list, zone, None)).items.into_iter().map(|line| line.item.content.title).collect()
}

#[test]
fn what_is_due_first_comes_first() {
    let f = fixture();
    let list = f.list("Schule");
    let berlin = Some(("08:00", "Europe/Berlin"));
    for (title, due) in [
        ("ohne", None),
        ("morgen", due("2026-12-22", None)),
        ("heute irgendwann", due("2026-12-21", None)),
        ("auch ohne", None),
        ("heute um acht", due("2026-12-21", berlin)),
        ("gestern", due("2026-12-20", None)),
    ] {
        f.change(|e| item::create(e, Target::List(&list), &Content { due, ..Content::titled(title) }));
    }
    let zone = TimeZone::get("Europe/Berlin").unwrap();
    let up = sorted(&f, &list, SortBy::Due, false, &zone);
    assert_eq!(up, ["gestern", "heute um acht", "heute irgendwann", "morgen", "ohne", "auch ohne"]);
    // the other way around, but without a date still at the end
    let down = sorted(&f, &list, SortBy::Due, true, &zone);
    assert_eq!(down, ["morgen", "heute irgendwann", "heute um acht", "gestern", "ohne", "auch ohne"]);
}

#[test]
fn times_in_two_zones_are_compared_as_moments() {
    let f = fixture();
    let list = f.list("Reise");
    for (title, date, time) in [
        // 23:00 in New York is 5:00 on the next day in Berlin
        ("Anruf", "2026-12-21", Some(("23:00", "America/New_York"))),
        ("Zug", "2026-12-22", Some(("04:00", "Europe/Berlin"))),
        ("Koffer", "2026-12-21", None),
    ] {
        f.change(|e| item::create(e, Target::List(&list), &Content { due: due(date, time), ..Content::titled(title) }));
    }
    let there = |zone: &str| sorted(&f, &list, SortBy::Due, false, &TimeZone::get(zone).unwrap());
    assert_eq!(there("Europe/Berlin"), ["Koffer", "Zug", "Anruf"]);
    // in New York both are on the 21st, before that day ends
    assert_eq!(there("America/New_York"), ["Zug", "Anruf", "Koffer"]);
}

#[test]
fn the_other_orders() {
    let f = fixture();
    let list = f.list("Schule");
    for (title, priority) in [("Übung 10", 1), ("Zeichnen", 0), ("übung 9", 3), ("Aufsatz", 0), ("Mathe", 3)] {
        f.change(|e| item::create(e, Target::List(&list), &Content { priority, ..Content::titled(title) }));
    }
    let order = |by, desc| sorted(&f, &list, by, desc, &TimeZone::UTC);
    let manual = ["Übung 10", "Zeichnen", "übung 9", "Aufsatz", "Mathe"];
    assert_eq!(order(SortBy::Manual, false), manual);
    assert_eq!(order(SortBy::Created, false), manual);
    // equals keep their manual order, also the other way around, and no priority stays at the end
    assert_eq!(order(SortBy::Priority, false), ["übung 9", "Mathe", "Übung 10", "Zeichnen", "Aufsatz"]);
    assert_eq!(order(SortBy::Priority, true), ["Übung 10", "übung 9", "Mathe", "Zeichnen", "Aufsatz"]);
    assert_eq!(order(SortBy::Title, false), ["Aufsatz", "Mathe", "übung 9", "Übung 10", "Zeichnen"]);
    assert_eq!(order(SortBy::Title, true), ["Zeichnen", "Übung 10", "übung 9", "Mathe", "Aufsatz"]);
    let backwards: Vec<&str> = manual.into_iter().rev().collect();
    assert_eq!(order(SortBy::Manual, true), backwards);
    assert_eq!(order(SortBy::Created, true), backwards);
}

#[test]
fn every_level_is_sorted_and_sections_keep_their_order() {
    let f = fixture();
    let list = f.change(|e| list::create(e, "Einkauf", "", Sort { by: SortBy::Title, desc: false }));
    let (market, baker) = (f.section(&list, "Markt"), f.section(&list, "Bäcker"));
    let cake = f.item(Target::Section(&market), "Kuchen");
    f.item(Target::Section(&market), "Apfel");
    f.item(Target::Item(&cake), "Mehl");
    f.item(Target::Item(&cake), "Eier");
    f.item(Target::Section(&baker), "Brot");
    f.item(Target::List(&list), "Zahnpasta");
    f.item(Target::List(&list), "Batterien");
    let expected = ["- Batterien", "- Zahnpasta", "Markt", "- Apfel", "- Kuchen", "-- Eier", "-- Mehl", "Bäcker", "- Brot"];
    assert_eq!(f.picture(&list), expected);
}

#[test]
fn a_line_carries_its_tags() {
    let f = fixture();
    let list = f.list("Schule");
    let talk = f.item(Target::List(&list), "Referat");
    let slides = f.item(Target::Item(&talk), "Folien");
    f.change(|e| {
        tags::add(e, Owner::Task, &talk, "Deutsch")?;
        tags::add(e, Owner::Task, &talk, "Abgabe")?;
        tags::add(e, Owner::Task, &slides, "Computer")
    });
    let tags: Vec<Vec<String>> = f.contents(&list).items.into_iter().map(|line| line.tags).collect();
    assert_eq!(tags, [vec!["Abgabe", "Deutsch"], vec!["Computer"]]);
}

/// The model may nest as deep as it likes; that must not end the app.
#[test]
fn deep_nesting_is_no_problem() {
    let f = fixture();
    let list = f.list("Tief");
    let mut at = f.item(Target::List(&list), "0");
    f.change(|e| {
        for n in 1..300 {
            at = item::create(e, Target::Item(&at), &Content::titled(&n.to_string()))?;
        }
        Ok(())
    });
    assert_eq!(f.contents(&list).items.last().unwrap().depth, 299);
    assert_eq!(f.change(|e| list::delete(e, &list, true))[&Table::Task], 300);
}
