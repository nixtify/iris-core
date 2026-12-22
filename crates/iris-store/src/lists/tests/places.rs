use super::*;
use crate::text::NameFault;
use place::Details;

#[test]
fn a_place_is_saved_changed_and_found() {
    let f = fixture();
    let details = Details { name: " Zahnarzt ".into(), address: "Beispielweg 1\n12345 Musterstadt\n".into(), coordinates: Some((52.5, 13.4)) };
    let id = f.change(|e| place::create(e, &details));
    f.change(|e| place::create(e, &Details { name: "ZAHNARZT".into(), ..Details::default() }));
    f.change(|e| place::create(e, &Details { name: "Apotheke".into(), ..Details::default() }));
    let both = f.look(|r| place::find(r, "zahnarzt"));
    assert_eq!(both.len(), 2);
    let saved = Details { name: "Zahnarzt".into(), address: "Beispielweg 1\n12345 Musterstadt".into(), coordinates: Some((52.5, 13.4)) };
    assert!(both.contains(&Place { id: id.clone(), details: saved.clone() }));
    f.change(|e| place::update(e, &id, |d| d.name = "Kieferorthopäde".into()));
    let names: Vec<String> = f.look(place::all).into_iter().map(|place| place.details.name).collect();
    assert_eq!(names, ["Apotheke", "Kieferorthopäde", "ZAHNARZT"]);
    assert_eq!(f.look(|r| place::find(r, "Kieferorthopäde"))[0].details, Details { name: "Kieferorthopäde".into(), ..saved });
    f.undone(|e| place::update(e, &id, |d| d.coordinates = None));
}

#[test]
fn a_place_that_does_not_fit_is_refused() {
    let f = fixture();
    let place = |name: &str, coordinates| Details { name: name.into(), address: String::new(), coordinates };
    assert_eq!(f.refused(|e| place::create(e, &place("", None))), Refusal::name("name", NameFault::Empty));
    assert_eq!(f.refused(|e| place::create(e, &place(&"ü".repeat(201), None))), Refusal::name("name", NameFault::TooLong { max: 200 }));
    for coordinates in [(91.0, 0.0), (0.0, -180.5), (f64::NAN, 0.0), (f64::NAN, f64::NAN), (0.0, f64::INFINITY)] {
        assert_eq!(f.refused(|e| place::create(e, &place("Zoo", Some(coordinates)))), Refusal::invalid("coordinates"), "{coordinates:?}");
    }
    assert_eq!(f.refused(|e| place::update(e, "weg", |_| {})), Refusal::not_found("id", "weg"));
    assert_eq!(f.refused(|e| place::delete(e, "weg")), Refusal::not_found("id", "weg"));
}

#[test]
fn deleting_a_place_leaves_its_items() {
    let f = fixture();
    let list = f.list("Termine");
    let id = f.change(|e| place::create(e, &Details { name: "Zoo".into(), ..Details::default() }));
    let item = f.change(|e| item::create(e, Target::List(&list), &Content { place_id: Some(id.clone()), ..Content::titled("Karten") }));
    f.undone(|e| place::delete(e, &id));
    assert_eq!(f.change(|e| place::delete(e, &id)), 1);
    assert_eq!(f.get(&item).content, Content::titled("Karten"));
}
