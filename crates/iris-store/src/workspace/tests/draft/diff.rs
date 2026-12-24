//! What the person sees of a draft before the yes.

use super::super::random::{rows, Dice};
use super::random::{mix, run, started};
use super::*;
use crate::compare::{Comparison, Side};
use crate::lists::{self, Target};
use crate::notes::{merge, note};
use crate::refusal;
use crate::tags::{self, Owner};
use crate::workspace::{Change, Counts, Diff, Kind};

fn drafted(f: &Fixture, change: impl FnOnce(&mut Edit) -> refusal::Result<()>) -> OpenDraft {
    let draft = f.begin_draft(&begin_step(f), None).unwrap();
    let open = f.open_draft(&draft.id).unwrap();
    open.try_edit(change).unwrap();
    open
}

const MOVED: Kind = Kind::Kept { changed: false, moved: true };
const CHANGED: Kind = Kind::Kept { changed: true, moved: false };
const BOTH: Kind = Kind::Kept { changed: true, moved: true };

fn lines(diff: &Diff) -> Vec<(&str, &Kind)> {
    diff.rows.iter().map(|row| (row.id.as_str(), &row.kind)).collect()
}

fn find<'a>(diff: &'a Diff, id: &str) -> &'a Change {
    diff.rows.iter().find(|row| row.id == id).unwrap_or_else(|| panic!("no row for {id}"))
}

#[test]
fn every_row_stands_where_it_is_or_was() {
    let f = filled();
    f.user(|e| {
        folder(e, "Archiv", None)?;
        note(e, "alt", Some("Mathe"))?;
        note(e, "bleibt", Some("Schule"))
    });
    let open = drafted(&f, |e| {
        folder(e, "Ideen", Some("Schule"))?;
        set(e, Table::Note, "Idee", json!({"folder_id": "Ideen", "title": "Plan", "body": "Text von Idee\nund mehr"}))?;
        note(e, "neu", Some("Ideen"))?;
        set(e, Table::Folder, "Archiv", json!({"name": "Ablage"}))?;
        note::delete(e, "alt")?;
        note::set_pinned(e, "Brüche", true)?;
        lists::item::complete(e, "Milch")?;
        task(e, "Brot", "Einkauf", None, None)?;
        list(e, "Baumarkt")?;
        Ok(e.insert(Table::Tag, row(json!({"id": "Tag", "name": "Tag"}))).map(drop)?)
    });
    let diff = open.diff().unwrap();
    let expected = [
        ("Brüche", &CHANGED),
        ("alt", &Kind::Removed),
        ("Ideen", &Kind::Added),
        ("Idee", &BOTH),
        ("neu", &Kind::Added),
        ("Archiv", &CHANGED),
        ("Brot", &Kind::Added),
        ("Milch", &CHANGED),
        ("Dose", &CHANGED),
        ("Baumarkt", &Kind::Added),
        ("Tag", &Kind::Added),
    ];
    assert_eq!(lines(&diff), expected);

    let idea = find(&diff, "Idee");
    assert_eq!((idea.title.as_str(), &idea.parent), ("Plan", &Some((Table::Folder, "Ideen".into()))));
    assert_eq!((&idea.path[..], &idea.from), (&["Schule".into(), "Ideen".into()][..], &Some(vec![])));
    assert_eq!((&idea.was, &idea.now, idea.lines), (&row(json!({"title": "Idee"})), &row(json!({"title": "Plan"})), Some(1)));
    let gone = find(&diff, "alt");
    assert_eq!((gone.title.as_str(), &gone.path[..], &gone.from, gone.lines), ("alt", &["Schule".into(), "Mathe".into()][..], &None, Some(1)));
    assert_eq!(find(&diff, "Dose").path, ["Einkauf", "Aldi", "Milch"]);

    let none = Counts::default();
    let expected = [
        (Table::Folder, Counts { added: 1, changed: 1, unchanged: 2, ..none }),
        (Table::Note, Counts { added: 1, removed: 1, changed: 2, moved: 1, unchanged: 1, ..none }),
        (Table::Tag, Counts { added: 1, unchanged: 1, ..none }),
        (Table::List, Counts { added: 1, unchanged: 1, ..none }),
        (Table::Section, Counts { unchanged: 1, ..none }),
        (Table::Place, Counts { unchanged: 1, ..none }),
        (Table::Task, Counts { added: 1, changed: 2, ..none }),
    ];
    assert_eq!(diff.counts, BTreeMap::from(expected));
}

#[test]
fn what_lies_in_something_that_moves_does_not_move() {
    let f = filled();
    f.user(|e| folder(e, "Archiv", None).and(list(e, "Baumarkt")));
    let open = drafted(&f, |e| {
        set(e, Table::Folder, "Schule", json!({"parent_id": "Archiv"}))?;
        lists::item::move_to(e, "Milch", Target::List("Baumarkt"))
    });
    let diff = open.diff().unwrap();
    assert_eq!(lines(&diff), [("Schule", &MOVED), ("Milch", &MOVED)]);
    assert_eq!((&find(&diff, "Milch").from, &find(&diff, "Milch").path[..]), (&Some(vec!["Einkauf".into(), "Aldi".into()]), &["Baumarkt".into()][..]));
    assert_eq!((diff.counts[&Table::Note].unchanged, diff.counts[&Table::Task].unchanged), (2, 1));
}

#[test]
fn another_place_among_the_same_siblings_is_a_move_without_a_from() {
    let f = filled();
    f.user(|e| note(e, "zwei", None));
    let diff = drafted(&f, |e| note::reorder(e, "zwei", Slot::First)).diff().unwrap();
    assert_eq!(lines(&diff), [("zwei", &MOVED)]);
    assert_eq!(diff.rows[0].from, None);
}

#[test]
fn a_merged_note_says_where_it_went() {
    let f = filled();
    f.user(|e| note(e, "drei", None));
    let open = drafted(&f, |e| merge(e, &["Brüche", "drei"], "Idee").and(note::rename(e, "Idee", "Alles")));
    let into = Kind::Merged { into: Named { table: Table::Note, id: "Idee".into(), name: "Alles".into() } };
    let diff = open.diff().unwrap();
    assert_eq!(lines(&diff), [("Brüche", &into), ("Idee", &CHANGED), ("drei", &into)]);
    assert_eq!((find(&diff, "Brüche").lines, find(&diff, "Idee").lines), (None, Some(8)));
    let counts = diff.counts[&Table::Note];
    assert_eq!((counts.merged, counts.removed, counts.changed, counts.unchanged), (2, 0, 1, 0));

    // and is deleted once its words are gone, as `deletions` says
    open.try_edit(|e| note::replace(e, "Idee", "Text von drei", "")).unwrap();
    let diff = open.diff().unwrap();
    assert_eq!((&find(&diff, "Brüche").kind, &find(&diff, "drei").kind), (&into, &Kind::Removed));
    assert_eq!(open.deletions().unwrap(), [named(Table::Note, "drei")]);

    // the note it all went into stays, but loses its own words
    assert!(!find(&diff, "Idee").loses);
    open.try_edit(|e| note::replace(e, "Idee", "Text von Idee", "")).unwrap();
    let diff = open.diff().unwrap();
    assert_eq!(diff.rows.iter().filter(|row| row.loses).map(|row| (row.id.as_str(), &row.kind)).collect::<Vec<_>>(), [("Idee", &CHANGED)]);
    let named: Vec<_> = open.deletions().unwrap().into_iter().map(|row| row.name).collect();
    assert_eq!(named, ["Alles", "drei"]);
}

#[test]
fn tags_belong_to_the_row_that_carries_them() {
    let f = filled();
    f.user(|e| [("1", "Süß"), ("2", "b")].into_iter().try_for_each(|(id, name)| e.insert(Table::Tag, row(json!({"id": id, "name": name}))).map(drop)));
    let open = drafted(&f, |e| {
        tags::add(e, Owner::Note, "Brüche", "Süß")?;
        tags::add(e, Owner::Note, "Brüche", "b")?;
        tags::remove(e, Owner::Task, "Milch", "Eilig")
    });
    let diff = open.diff().unwrap();
    assert_eq!(lines(&diff), [("Brüche", &CHANGED), ("Milch", &CHANGED)]);
    assert_eq!((&diff.rows[0].tags_given[..], &diff.rows[1].tags_taken[..]), (&["b".into(), "Süß".into()][..], &["Eilig".into()][..]));
    assert!(diff.rows[0].tags_taken.is_empty() && diff.rows[1].tags_given.is_empty());

    // given and taken again is nothing; a tag that goes or gets a name is one row, not one for each that carries it
    open.try_edit(|e| {
        tags::remove(e, Owner::Note, "Brüche", "Süß")?;
        tags::remove(e, Owner::Note, "Brüche", "b")?;
        tags::delete(e, "eilig")
    })
    .unwrap();
    assert_eq!(lines(&open.diff().unwrap()), [("eilig", &Kind::Removed)]);
}

#[test]
fn what_looks_as_before_is_not_listed() {
    let f = filled();
    f.user(|e| set(e, Table::Note, "Idee", json!({"body": "a\r\nb"})));
    let open = drafted(&f, |e| {
        note::rename(e, "Brüche", "x")?;
        note::rename(e, "Brüche", "Brüche")?;
        // only how its lines end is another
        note::replace(e, "Idee", "b", "b\n")?;
        let new = note::create(e, None, "kurz da", "")?;
        note::delete(e, &new)
    });
    let diff = open.diff().unwrap();
    assert_eq!(diff.rows, []);
    assert_eq!(diff.counts[&Table::Note], Counts { unchanged: 2, ..Counts::default() });
}

#[test]
fn a_place_is_shown_by_its_name() {
    let f = filled();
    let open = drafted(&f, |e| {
        e.insert(Table::Place, row(json!({"id": "q", "name": "Beispielweg"})))?;
        set(e, Table::Place, "p", json!({"name": "Neuer Platz"}))?;
        Ok(set(e, Table::Task, "Milch", json!({"place_id": "q", "quantity": 2}))?)
    });
    let was = |open: &OpenDraft| find(&open.diff().unwrap(), "Milch").was["place_id"].clone();
    assert_eq!(was(&open), "Musterplatz", "the name it had then");
    open.edit(|e| e.delete(Table::Place, "p")).unwrap();
    let diff = open.diff().unwrap();
    assert_eq!(lines(&diff), [("Milch", &CHANGED), ("q", &Kind::Added), ("p", &Kind::Removed)]);
    assert_eq!(diff.rows[0].was, row(json!({"place_id": "Musterplatz", "quantity": 0.1 + 0.2})));
    assert_eq!(diff.rows[0].now, row(json!({"place_id": "Beispielweg", "quantity": 2.0})));
}

#[test]
fn the_text_is_compared_on_request() {
    let f = filled();
    let open = drafted(&f, |e| {
        note::replace(e, "Idee", "Text", "Satz")?;
        note::delete(e, "Brüche")?;
        note(e, "neu", None)?;
        lists::item::update(e, "Milch", |content| content.description = "Bio\nfrisch".into())
    });
    let sides = |table, id: &str| match open.compare(table, id).unwrap() {
        Comparison::Places(places) => places.into_iter().flat_map(|p| p.lines).map(|l| (l.side, l.pieces.concat_text())).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    let line = |side, text: &str| (side, text.to_string());
    assert_eq!(sides(Table::Note, "Idee"), [line(Side::Old, "Text von Idee"), line(Side::New, "Satz von Idee")]);
    assert_eq!(sides(Table::Note, "Brüche"), [line(Side::Old, "Text von Brüche")]);
    assert_eq!(sides(Table::Note, "neu"), [line(Side::New, "Text von neu")]);
    assert_eq!(sides(Table::Task, "Milch"), [line(Side::New, "Bio"), line(Side::New, "frisch")]);
    assert_eq!(sides(Table::Task, "Dose"), []);
    assert!(matches!(open.compare(Table::Note, "weg"), Err(Error::NoRow { .. })));
    assert_eq!(find(&open.diff().unwrap(), "Milch").lines, Some(2));
}

trait Text {
    fn concat_text(&self) -> String;
}

impl Text for Vec<(bool, String)> {
    fn concat_text(&self) -> String {
        self.iter().map(|(_, text)| text.as_str()).collect()
    }
}

/// Puts one note into another.
fn merge_any(open: &OpenDraft, dice: &mut Dice) -> Result<()> {
    let notes = ids(&open.copy, Table::Note);
    let (Some(from), Some(into)) = (dice.pick(&notes), dice.pick(&notes)) else { return Ok(()) };
    match open.try_edit(|e| merge(e, &[&from], &into)) {
        Err(refusal::Error::Store(error)) => Err(error),
        // it was the same note
        _ => Ok(()),
    }
}

/// Everything that differs between the two states is in the diff, and nothing else.
#[test]
fn the_diff_is_the_difference_between_the_two_states() {
    let (mut seen, mut merged, mut lost) = (0, 0, 0);
    for seed in 1..80 {
        let (f, mut dice): (Fixture, Dice) = started(seed);
        let start = rows(&f);
        let step = begin_step(&f);
        run(&f, &mut dice, 6, |dice| f.edit(&step, |e| mix(e, dice)));
        let draft = f.begin_draft(&step, None).unwrap();
        let open = f.open_draft(&draft.id).unwrap();
        run(&f, &mut dice, 30, |dice| if dice.roll(8) == 0 { merge_any(&open, dice) } else { open.edit(|e| mix(e, dice)) });
        let end = rows(&open.copy);
        let diff = open.diff().unwrap();
        seen += diff.rows.len();

        let link = |table: Table| matches!(table, Table::NoteTag | Table::TaskTag);
        let place = |table: Table| match table {
            Table::Folder => &["parent_id"][..],
            Table::Note => &["folder_id"],
            Table::Section => &["list_id"],
            Table::Task => &["parent_id", "section_id", "list_id"],
            _ => &[],
        };
        let lies = |table: Table, row: &Row| place(table).iter().find(|c| !row[**c].is_null()).map(|c| (*c, row[*c].clone()));
        for key in start.keys().chain(end.keys()).filter(|(table, _)| !link(*table)).collect::<BTreeSet<_>>() {
            let found = diff.rows.iter().find(|row| (row.table, &row.id) == (key.0, &key.1));
            let at = format!("seed {seed}, {key:?}");
            let (old, new) = match (start.get(key), end.get(key)) {
                (Some(old), Some(new)) => (old, new),
                (old, _) => {
                    let kind = &found.expect(&at).kind;
                    assert!(if old.is_some() { matches!(kind, Kind::Removed | Kind::Merged { .. }) } else { *kind == Kind::Added }, "{at}");
                    continue;
                }
            };
            let content = |c: &&String| !place(key.0).contains(&c.as_str()) && !["body", "place_id"].contains(&c.as_str()) && old[*c] != new[*c];
            let changed: BTreeSet<&String> = new.keys().filter(content).collect();
            let (moved, text) = (lies(key.0, old) != lies(key.0, new), old.get("body") != new.get("body"));
            match found {
                Some(row) => {
                    assert_eq!(row.was.keys().filter(|c| *c != "place_id").collect::<BTreeSet<_>>(), changed, "{at}");
                    assert!(changed.iter().all(|c| row.was[*c] == old[*c] && row.now[*c] == new[*c]), "{at}");
                    assert_eq!((row.from.is_some(), row.lines.is_some()), (moved, text), "{at}");
                }
                None => assert!(changed.is_empty() && !moved && !text, "{at}"),
            }
        }
        for (table, counts) in &diff.counts {
            let of = |rows: &super::super::random::Rows| rows.keys().filter(|(t, _)| t == table).count();
            assert_eq!(of(&start) + counts.added, of(&end) + counts.removed + counts.merged, "seed {seed}, {table:?}");
            let kept = diff.rows.iter().filter(|row| row.table == *table && matches!(row.kind, Kind::Kept { .. })).count();
            assert_eq!(counts.added + kept + counts.unchanged, of(&end), "seed {seed}, {table:?}");
        }
        // whatever a row lies in comes first
        for (n, row) in diff.rows.iter().enumerate() {
            let later = diff.rows[n..].iter().any(|other| row.parent.as_ref() == Some(&(other.table, other.id.clone())));
            assert!(!later, "seed {seed}, {row:?}");
        }
        let deleted: BTreeSet<String> = open.deletions().unwrap().into_iter().map(|row| row.id).collect();
        let named = diff.rows.iter().filter(|row| row.kind == Kind::Removed || row.loses);
        assert_eq!(deleted, named.map(|row| row.id.clone()).collect(), "seed {seed}");
        merged += diff.rows.iter().filter(|row| matches!(row.kind, Kind::Merged { .. })).count();
        lost += diff.rows.iter().filter(|row| row.loses).count();
    }
    assert!(seen > 500 && merged > 20 && lost > 20, "{seen} rows, {merged} merged, {lost} lost words");
}
