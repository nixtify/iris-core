use super::*;
use crate::text::NameFault;

fn due(date: &str, time: Option<(&str, &str)>) -> Option<Due> {
    Some(Due { date: date.into(), time: time.map(|(time, zone)| DueTime { time: time.into(), zone: zone.into() }) })
}

#[test]
fn an_item_keeps_every_field() {
    let f = fixture();
    let list = f.list("Schule");
    let place = f.change(|e| place::create(e, &place::Details { name: "Bücherei".into(), ..Default::default() }));
    let content = Content {
        title: "Was? Wann: [Buch] zurückgeben!".into(),
        description: "- [ ] **Ausweis**\n\n# Regal".into(),
        due: due("2028-02-29", Some(("08:05", "Europe/Berlin"))),
        priority: 3,
        place_id: Some(place),
        quantity: Some(1.5),
        unit: "kg".into(),
        remark: "im Angebot".into(),
    };
    let id = f.change(|e| item::create(e, Target::List(&list), &content));
    let item = f.get(&id);
    assert_eq!(item.content, content);
    assert_eq!((item.list_id.as_str(), item.section_id, item.parent_id, item.completed_at), (list.as_str(), None, None, None));
    assert_eq!((item.created_at, item.modified_at), (f.now.load(Ordering::Relaxed), f.now.load(Ordering::Relaxed)));

    f.undone(|e| item::update(e, &id, |c| *c = Content::titled("Buch")));
    f.change(|e| item::update(e, &id, |c| *c = Content::titled("Buch")));
    assert_eq!(f.get(&id).content, Content::titled("Buch"));
}

#[test]
fn a_change_leaves_the_other_fields_alone() {
    let f = fixture();
    let list = f.list("Einkauf");
    let content = Content { quantity: Some(15.0), unit: "Stück".into(), due: due("2026-12-24", None), ..Content::titled("Brötchen") };
    let id = f.change(|e| item::create(e, Target::List(&list), &content));
    f.change(|e| item::update(e, &id, |c| c.remark = "Dinkel".into()));
    assert_eq!(f.get(&id).content, Content { remark: "Dinkel".into(), ..content });
    // nothing new is no change and no step
    let (step, out) = f.step(|e| item::update(e, &id, |c| c.quantity = Some(15.0)));
    out.unwrap();
    assert!(f.ws.step(&step).is_err());
}

#[test]
fn texts_are_cleaned() {
    let f = fixture();
    let list = f.list("Einkauf");
    let content = Content { description: " \n".into(), unit: " kg ".into(), remark: "\u{200b} ".into(), ..Content::titled("  Ka\u{308}se ") };
    let id = f.change(|e| item::create(e, Target::List(&list), &content));
    assert_eq!(f.get(&id).content, Content { unit: "kg".into(), ..Content::titled("K\u{e4}se") });
}

#[test]
fn limits_hold_at_the_edge() {
    let f = fixture();
    let list = f.list("Einkauf");
    let content = Content {
        title: "ü".repeat(500),
        unit: "ü".repeat(20),
        remark: "ü".repeat(200),
        description: "ü".repeat(20_000),
        ..Content::default()
    };
    let id = f.change(|e| item::create(e, Target::List(&list), &content));
    assert_eq!(f.get(&id).content, content);
}

#[test]
fn a_field_that_does_not_fit_is_named() {
    let f = fixture();
    let list = f.list("Einkauf");
    let id = f.item(Target::List(&list), "Milch");
    type Break = Box<dyn Fn(&mut Content)>;
    let long = |field: &str, max| Refusal::name(field, NameFault::TooLong { max });
    let cases: Vec<(Refusal, Break)> = vec![
        (Refusal::name("title", NameFault::Empty), Box::new(|c| c.title = "\u{200b}".into())),
        (Refusal::name("title", NameFault::ControlCharacter), Box::new(|c| c.title = "a\nb".into())),
        (long("title", 500), Box::new(|c| c.title = "ü".repeat(501))),
        (long("unit", 20), Box::new(|c| c.unit = "ü".repeat(21))),
        (Refusal::name("unit", NameFault::ControlCharacter), Box::new(|c| c.unit = "k\tg".into())),
        (long("remark", 200), Box::new(|c| c.remark = "ü".repeat(201))),
        (Refusal::invalid("priority"), Box::new(|c| c.priority = 4)),
        (Refusal::invalid("priority"), Box::new(|c| c.priority = -1)),
        (Refusal::invalid("quantity"), Box::new(|c| c.quantity = Some(0.0))),
        (Refusal::invalid("quantity"), Box::new(|c| c.quantity = Some(-2.0))),
        (Refusal::invalid("quantity"), Box::new(|c| c.quantity = Some(f64::NAN))),
        (Refusal::invalid("quantity"), Box::new(|c| c.quantity = Some(f64::INFINITY))),
        (Refusal::invalid("due_date"), Box::new(|c| c.due = due("2026-02-30", None))),
        (Refusal::invalid("due_date"), Box::new(|c| c.due = due("morgen", None))),
        (Refusal::invalid("due_date"), Box::new(|c| c.due = due("", None))),
        (Refusal::invalid("due_time"), Box::new(|c| c.due = due("2026-12-24", Some(("24:00", "Europe/Berlin"))))),
        (Refusal::invalid("due_time"), Box::new(|c| c.due = due("2026-12-24", Some(("8:00", "Europe/Berlin"))))),
        (Refusal::invalid("due_zone"), Box::new(|c| c.due = due("2026-12-24", Some(("08:00", ""))))),
        (Refusal::invalid("due_zone"), Box::new(|c| c.due = due("2026-12-24", Some(("08:00", "Europe/Entenhausen"))))),
        (Refusal::not_found("place_id", ""), Box::new(|c| c.place_id = Some("weg".into()))),
    ];
    for (refusal, spoil) in cases {
        let mut content = Content::titled("Käse");
        spoil(&mut content);
        assert_eq!(f.refused(|e| item::create(e, Target::List(&list), &content)), refusal, "{content:?}");
        assert_eq!(f.refused(|e| item::update(e, &id, &spoil)), refusal, "{content:?}");
    }
}

#[test]
fn a_zone_is_stored_under_its_own_name() {
    let f = fixture();
    let list = f.list("Schule");
    let content = Content { due: due("2026-12-24", Some(("08:00", "europe/berlin"))), ..Content::titled("Probe") };
    let id = f.change(|e| item::create(e, Target::List(&list), &content));
    assert_eq!(f.get(&id).content.due, due("2026-12-24", Some(("08:00", "Europe/Berlin"))));
}
