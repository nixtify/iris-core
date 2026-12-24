use super::*;
use crate::refusal::Error;
use crate::text::NameFault;
use crate::workspace::{Origin, Row};
use crate::Workspace;
use std::sync::atomic::{AtomicI64, Ordering};

/// A workspace with a note and two items on a list, whose ids are their titles. Its clock moves on with every look.
fn workspace() -> Workspace {
    let now = AtomicI64::new(1_800_000_000_000);
    let ws = Workspace::in_memory().unwrap().with_clock(move || now.fetch_add(1_000, Ordering::Relaxed));
    change(&ws, |e| {
        e.insert(Table::Note, row([("id", "Referat"), ("title", "Referat")]))?;
        e.insert(Table::List, row([("id", "Schule"), ("name", "Schule")]))?;
        for title in ["Aufsatz", "Vokabeln"] {
            e.insert(Table::Task, row([("id", title), ("title", title), ("list_id", "Schule")]))?;
        }
        Ok(())
    });
    ws
}

fn row<const N: usize>(texts: [(&str, &str); N]) -> Row {
    columns(texts.map(|(column, text)| (column, text.into())))
}

/// One change as a step of its own; the id of the step and what came out.
fn step<T>(ws: &Workspace, f: impl FnOnce(&mut Edit) -> Result<T>) -> (String, Result<T>) {
    let step = ws.begin_step(Origin::Agent, None, "").unwrap();
    let out = ws.try_edit(&step, f);
    ws.end_step(&step).unwrap();
    (step, out)
}

fn change<T>(ws: &Workspace, f: impl FnOnce(&mut Edit) -> Result<T>) -> T {
    step(ws, f).1.unwrap()
}

/// Every tag with its colour, and every link.
fn picture(ws: &Workspace) -> (Vec<Tag>, Vec<(String, String)>) {
    let links = "SELECT note_id, tag_id FROM note_tag UNION ALL SELECT task_id, tag_id FROM task_tag ORDER BY 1, 2";
    ws.try_read(|r| Ok((all(r)?, r.rows(links, [], |r| Ok((r.get(0)?, r.get(1)?)))?))).unwrap()
}

/// Runs `f` and checks that it is refused and changes nothing.
fn refused<T: std::fmt::Debug>(ws: &Workspace, f: impl FnOnce(&mut Edit) -> Result<T>) -> Refusal {
    let before = picture(ws);
    let refusal = match step(ws, f).1 {
        Err(Error::Refused(refusal)) => refusal,
        other => panic!("not refused: {other:?}"),
    };
    assert_eq!(picture(ws), before);
    refusal
}

fn names(tags: Vec<Tag>) -> Vec<String> {
    tags.into_iter().map(|tag| tag.name).collect()
}

fn of_owner(ws: &Workspace, owner: Owner, id: &str) -> Vec<String> {
    names(ws.try_read(|r| of(r, owner, id)).unwrap())
}

#[test]
fn a_tag_is_created_found_renamed_and_coloured() {
    let ws = workspace();
    let id = change(&ws, |e| create(e, "  Straße ", "teal"));
    let tag = ws.try_read(|r| find(r, " STRASSE ")).unwrap().unwrap();
    assert_eq!(tag, Tag { id: id.clone(), name: "Straße".into(), color: "teal".into() });
    change(&ws, |e| rename(e, &id, "straße"));
    change(&ws, |e| set_color(e, &id, ""));
    assert_eq!(ws.try_read(all).unwrap(), [Tag { id, name: "straße".into(), color: String::new() }]);
    assert_eq!(ws.try_read(|r| find(r, "Strase")).unwrap(), None);
}

#[test]
fn tags_come_in_the_order_of_their_names() {
    let ws = workspace();
    for name in ["Zoo", "Klasse 10", "Ärzte", "Klasse 9"] {
        change(&ws, |e| add(e, Owner::Note, "Referat", name));
    }
    let expected = ["Ärzte", "Klasse 9", "Klasse 10", "Zoo"];
    assert_eq!(names(ws.try_read(all).unwrap()), expected);
    assert_eq!(of_owner(&ws, Owner::Note, "Referat"), expected);
}

#[test]
fn a_bad_name_or_colour_is_refused() {
    let ws = workspace();
    let id = change(&ws, |e| create(e, "Schule", "red"));
    change(&ws, |e| create(e, "Arbeit", ""));
    let long = "ü".repeat(41);
    for (name, fault) in [("", NameFault::Empty), ("\u{200b}", NameFault::Empty), ("a\nb", NameFault::ControlCharacter), (&long, NameFault::TooLong { max: 40 })] {
        assert_eq!(refused(&ws, |e| create(e, name, "")), Refusal::name("name", fault), "{name:?}");
        assert_eq!(refused(&ws, |e| rename(e, &id, name)), Refusal::name("name", fault), "{name:?}");
        assert_eq!(refused(&ws, |e| add(e, Owner::Task, "Aufsatz", name)), Refusal::name("tag", fault), "{name:?}");
    }
    let taken = |name: &str| Refusal::NameTaken { field: "name".into(), name: name.into() };
    assert_eq!(refused(&ws, |e| create(e, "SCHULE", "")), taken("SCHULE"));
    assert_eq!(refused(&ws, |e| rename(e, &id, "arbeit")), taken("arbeit"));
    for color in ["#ff0000", "Red", "dark red", "abcdefghijklmnopqrstu"] {
        assert_eq!(refused(&ws, |e| create(e, "Neu", color)), Refusal::invalid("color"), "{color}");
        assert_eq!(refused(&ws, |e| set_color(e, &id, color)), Refusal::invalid("color"), "{color}");
    }
    // the longest that fit
    change(&ws, |e| create(e, &"ü".repeat(40), "abcdefghijklmnopqrst"));
}

#[test]
fn one_tag_finds_notes_and_items() {
    let ws = workspace();
    let made = change(&ws, |e| add(e, Owner::Note, "Referat", "Deutsch"));
    // a tag that is new has no colour yet
    assert_eq!(ws.try_read(all).unwrap(), [Tag { id: made.clone(), name: "Deutsch".into(), color: String::new() }]);
    assert_eq!(change(&ws, |e| add(e, Owner::Task, "Aufsatz", " DEUTSCH ")), made);
    // a second time changes nothing, so there is no step to undo
    let (again, id) = step(&ws, |e| add(e, Owner::Task, "Aufsatz", "deutsch"));
    assert_eq!(id.unwrap(), made);
    assert!(ws.step(&again).is_err());
    change(&ws, |e| add(e, Owner::Task, "Vokabeln", "Englisch"));

    let holders = |owner| ws.try_read(|r| holders(r, owner, &made)).unwrap();
    assert_eq!((holders(Owner::Note), holders(Owner::Task)), (vec!["Referat".to_string()], vec!["Aufsatz".to_string()]));
    assert_eq!(of_owner(&ws, Owner::Task, "Aufsatz"), ["Deutsch"]);
    assert_eq!(of_owner(&ws, Owner::Task, "Vokabeln"), ["Englisch"]);
}

#[test]
fn holders_begin_with_the_one_changed_last() {
    let ws = workspace();
    let id = change(&ws, |e| {
        add(e, Owner::Task, "Aufsatz", "Schule")?;
        add(e, Owner::Task, "Vokabeln", "Schule")
    });
    for (title, remark) in [("Aufsatz", "a"), ("Vokabeln", "b"), ("Aufsatz", "c")] {
        change(&ws, |e| Ok(e.update(Table::Task, title, row([("remark", remark)]))?));
        assert_eq!(ws.try_read(|r| holders(r, Owner::Task, &id)).unwrap()[0], title);
    }
}

#[test]
fn a_tag_is_taken_away_but_stays() {
    let ws = workspace();
    change(&ws, |e| {
        add(e, Owner::Task, "Aufsatz", "Deutsch")?;
        add(e, Owner::Task, "Vokabeln", "Deutsch")
    });
    change(&ws, |e| remove(e, Owner::Task, "Aufsatz", " deutsch"));
    assert_eq!(of_owner(&ws, Owner::Task, "Aufsatz"), [""; 0]);
    assert_eq!(of_owner(&ws, Owner::Task, "Vokabeln"), ["Deutsch"]);
    // not carried, and not known at all
    for tag in ["Deutsch", "Mathe"] {
        assert_eq!(refused(&ws, |e| remove(e, Owner::Task, "Aufsatz", tag)), Refusal::not_found("tag", tag));
    }
    change(&ws, |e| remove(e, Owner::Task, "Vokabeln", "Deutsch"));
    assert_eq!(names(ws.try_read(all).unwrap()), ["Deutsch"]);
}

#[test]
fn deleting_a_tag_leaves_what_carried_it() {
    let ws = workspace();
    let id = change(&ws, |e| {
        add(e, Owner::Note, "Referat", "Deutsch")?;
        add(e, Owner::Task, "Aufsatz", "Deutsch")
    });
    let before = picture(&ws);
    let (deleted, out) = step(&ws, |e| delete(e, &id));
    out.unwrap();
    assert_eq!(picture(&ws), (vec![], vec![]));
    assert_eq!(of_owner(&ws, Owner::Note, "Referat"), [""; 0]);
    ws.undo(&deleted).unwrap();
    assert_eq!(picture(&ws), before);
}

#[test]
fn undo_takes_a_new_tag_back_with_its_link() {
    let ws = workspace();
    change(&ws, |e| add(e, Owner::Note, "Referat", "Schule"));
    let before = picture(&ws);
    let (tagged, out) = step(&ws, |e| {
        add(e, Owner::Task, "Aufsatz", "Schule")?;
        add(e, Owner::Task, "Aufsatz", "Deutsch")
    });
    out.unwrap();
    ws.undo(&tagged).unwrap();
    assert_eq!(picture(&ws), before);
}

#[test]
fn a_missing_row_is_named() {
    let ws = workspace();
    let missing = Refusal::not_found("id", "weg");
    for owner in [Owner::Note, Owner::Task] {
        assert_eq!(refused(&ws, |e| add(e, owner, "weg", "Schule")), missing);
        assert_eq!(refused(&ws, |e| remove(e, owner, "weg", "Schule")), missing);
        assert_eq!(refused(&ws, |e| of(e, owner, "weg")), missing);
        assert_eq!(refused(&ws, |e| holders(e, owner, "weg")), missing);
    }
    // an id of the other kind is as good as none
    assert_eq!(refused(&ws, |e| add(e, Owner::Task, "Referat", "Schule")), Refusal::not_found("id", "Referat"));
    assert_eq!(refused(&ws, |e| rename(e, "weg", "Neu")), missing);
    assert_eq!(refused(&ws, |e| set_color(e, "weg", "red")), missing);
    assert_eq!(refused(&ws, |e| delete(e, "weg")), missing);
}

#[test]
fn how_many_carry_a_tag_is_counted_per_kind() {
    let ws = workspace();
    change(&ws, |e| {
        add(e, Owner::Note, "Referat", "Deutsch")?;
        add(e, Owner::Task, "Aufsatz", "Deutsch")?;
        add(e, Owner::Task, "Vokabeln", "Deutsch")?;
        create(e, "Alt", "")
    });
    let found: Vec<_> = ws.try_read(usage).unwrap().into_iter().map(|u| (u.tag.name, u.notes, u.tasks)).collect();
    assert_eq!(found, [("Alt".to_string(), 0, 0), ("Deutsch".to_string(), 1, 2)]);
}

#[test]
fn two_spellings_become_one_tag_and_undo_brings_both_back() {
    let ws = workspace();
    let (wrong, right) = change(&ws, |e| {
        let wrong = add(e, Owner::Note, "Referat", "Schuel")?;
        add(e, Owner::Task, "Aufsatz", "Schuel")?;
        // this one has both already
        add(e, Owner::Task, "Vokabeln", "Schuel")?;
        Ok((wrong, add(e, Owner::Task, "Vokabeln", "Schule")?))
    });
    let before = picture(&ws);
    let (merged, out) = step(&ws, |e| merge(e, &wrong, &right));
    out.unwrap();
    assert_eq!(names(ws.try_read(all).unwrap()), ["Schule"]);
    for (owner, id) in [(Owner::Note, "Referat"), (Owner::Task, "Aufsatz"), (Owner::Task, "Vokabeln")] {
        assert_eq!(of_owner(&ws, owner, id), ["Schule"]);
    }
    ws.undo(&merged).unwrap();
    assert_eq!(picture(&ws), before);

    assert_eq!(refused(&ws, |e| merge(e, &right, &right)), Refusal::invalid("into"));
    assert_eq!(refused(&ws, |e| merge(e, &right, "weg")), Refusal::not_found("into", "weg"));
    assert_eq!(refused(&ws, |e| merge(e, "weg", &right)), Refusal::not_found("id", "weg"));
}

#[test]
fn tags_are_counted_among_some_notes() {
    let ws = workspace();
    let other = change(&ws, |e| {
        add(e, Owner::Note, "Referat", "Deutsch")?;
        let other = e.insert(Table::Note, row([("id", "Plan"), ("title", "Plan")]))?;
        add(e, Owner::Note, &other, "Deutsch")?;
        add(e, Owner::Note, &other, "Bio")?;
        create(e, "Alt", "")?;
        Ok(other)
    });
    let found = |notes: &[&str]| -> Vec<(String, usize)> {
        let notes: Vec<String> = notes.iter().map(|id| id.to_string()).collect();
        ws.try_read(|r| usage_among(r, &notes)).unwrap().into_iter().map(|(tag, count)| (tag.name, count)).collect()
    };
    let counted = |bio, german| vec![("Alt".to_string(), 0), ("Bio".to_string(), bio), ("Deutsch".to_string(), german)];
    assert_eq!(found(&["Referat", &other]), counted(1, 2));
    assert_eq!(found(&["Referat", "Referat"]), counted(0, 1));
    assert_eq!(found(&[]), counted(0, 0));
    assert!(ws.try_read(|r| usage_among(r, &["weg".to_string()])).is_err());
}
