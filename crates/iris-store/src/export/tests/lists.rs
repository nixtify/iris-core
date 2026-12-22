use super::*;
use crate::lists::place::{self, Details};
use crate::lists::{Due, DueTime, SortBy};

fn shopping(f: &Fixture) -> String {
    f.change(|e| list::create(e, "Einkauf", "teal", crate::lists::Sort::default()))
}

/// The file without its head.
fn text(f: &Fixture) -> String {
    f.content("Listen/Einkauf.md").split_once("\n---\n").unwrap().1.to_string()
}

fn due(date: &str, time: Option<(&str, &str)>) -> Option<Due> {
    Some(Due { date: date.into(), time: time.map(|(time, zone)| DueTime { time: time.into(), zone: zone.into() }) })
}

#[test]
fn an_empty_list_is_a_head() {
    let f = fixture();
    let id = shopping(&f);
    let expected = format!("---\nkind: \"list\"\nid: \"{id}\"\ntitle: \"Einkauf\"\ncolor: \"teal\"\ncreated: 2027-01-15T08:00:01Z\nmodified: 2027-01-15T08:00:01Z\n---\n");
    assert_eq!(f.content("Listen/Einkauf.md"), expected);
}

#[test]
fn a_list_with_sections_quantities_and_subtasks() {
    let f = fixture();
    let id = shopping(&f);
    f.change(|e| {
        item::create(e, Target::List(&id), &Content::titled("Pfand mitnehmen"))?;
        let market = section::create(e, &id, "Wochenmarkt")?;
        section::create(e, &id, "Drogerie")?;
        let flour = Content { quantity: Some(1.5), unit: "kg".into(), remark: "Type 405".into(), ..Content::titled("Mehl") };
        item::create(e, Target::Section(&market), &flour)?;
        let cake = item::create(e, Target::Section(&market), &Content::titled("Kuchen"))?;
        let eggs = item::create(e, Target::Item(&cake), &Content { quantity: Some(6.0), ..Content::titled("Eier") })?;
        item::create(e, Target::Item(&eggs), &Content::titled("Bio"))?;
        item::create(e, Target::Item(&cake), &Content::titled("Zucker"))?;
        item::complete(e, &eggs)
    });
    let expected = "
- [ ] Pfand mitnehmen

## Wochenmarkt

- [ ] 1,5 kg Mehl (Type 405)
- [ ] Kuchen
  - [x] 6 Eier
    - [x] Bio
  - [ ] Zucker

## Drogerie
";
    assert_eq!(text(&f), expected);
}

#[test]
fn an_item_shows_everything_that_is_set() {
    let f = fixture();
    let id = shopping(&f);
    f.change(|e| {
        let place = place::create(e, &Details { name: "Markt *Mitte*".into(), ..Details::default() })?;
        let full = Content {
            title: "Käse".into(),
            description: "Am Stück,\r\n\r\n```\nnicht *gerieben*\n".into(),
            due: due("2027-01-16", Some(("18:00", "Europe/Berlin"))),
            priority: 3,
            place_id: Some(place),
            quantity: Some(0.25),
            unit: "kg".into(),
            remark: "im Angebot".into(),
        };
        let cheese = item::create(e, Target::List(&id), &full)?;
        tags::add(e, tags::Owner::Task, &cheese, "lange  Reise")?;
        tags::add(e, tags::Owner::Task, &cheese, "Abendbrot")?;
        item::create(e, Target::Item(&cheese), &Content { priority: 2, due: due("2027-01-17", None), ..Content::titled("Messer") })?;
        item::create(e, Target::List(&id), &Content { priority: 1, unit: "Bund".into(), ..Content::titled("Radieschen") })
    });
    let expected = "
- [ ] 0,25 kg Käse (im Angebot) #Abendbrot #lange_Reise 📍 Markt \\*Mitte\\* ⏫ 📅 2027-01-16 18:00 (Europe/Berlin)
  > Am Stück,
  >
  > ```
  > nicht *gerieben*
  - [ ] Messer 🔼 📅 2027-01-17
- [ ] Bund Radieschen 🔽
";
    assert_eq!(text(&f), expected);
    // the zone is only worth a word when the person is somewhere else
    let there = f.files_with(&WORDS, &TimeZone::get("Europe/Berlin").unwrap());
    assert!(there.iter().any(|file| file.content.contains("📅 2027-01-16 18:00\n")));
}

#[test]
fn a_list_keeps_the_order_it_is_shown_in() {
    let f = fixture();
    let id = shopping(&f);
    f.change(|e| {
        for title in ["Zucker", "Apfel 10", "Apfel 9"] {
            item::create(e, Target::List(&id), &Content::titled(title))?;
        }
        list::set_sort(e, &id, crate::lists::Sort { by: SortBy::Title, desc: false })
    });
    assert_eq!(text(&f), "\n- [ ] Apfel 9\n- [ ] Apfel 10\n- [ ] Zucker\n");
}

#[test]
fn lists_with_one_file_name_get_numbers_by_age() {
    let f = fixture();
    for name in ["a/b", "a:b", "A?B", "CON", ".."] {
        f.change(|e| list::create(e, name, "", crate::lists::Sort::default()));
    }
    let mut paths = f.paths();
    paths.sort_by_key(|path| path.to_lowercase());
    assert_eq!(paths[1..], ["Listen/a_b (2).md", "Listen/A_B (3).md", "Listen/a_b.md", "Listen/CON_.md", "Listen/Unbenannt.md"]);
}
