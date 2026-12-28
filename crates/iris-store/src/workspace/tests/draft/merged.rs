//! Merging notes, and which draft deletes something.

use super::*;
use crate::notes::{merge, note};
use crate::refusal::{self, Refusal};
use crate::tags::{self, Owner};

/// `filled()` with three notes to put together; "a" has its title in its text.
fn notes() -> Fixture {
    let f = filled();
    f.user(|e| {
        for (id, title, body) in [("a", "Kuchen", "# Kuchen\r\n3 Eier\r\n"), ("b", "Backen: *Tipps*", "  Ofen vorheizen\n\n- [ ] Form"), ("c", "Leer", " \n")] {
            e.insert(Table::Note, row(json!({"id": id, "folder_id": "Schule", "title": title, "body": body})))?;
        }
        e.insert(Table::Tag, row(json!({"id": "süß", "name": "Süß"})))?;
        e.insert(Table::NoteTag, row(json!({"note_id": "a", "tag_id": "süß"})))?;
        e.insert(Table::NoteTag, row(json!({"note_id": "a", "tag_id": "eilig"})))
    });
    f
}

/// A draft with these changes.
fn drafted(f: &Fixture, change: impl FnOnce(&mut Edit) -> refusal::Result<()>) -> (Draft, OpenDraft) {
    let draft = f.begin_draft(&begin_step(f), None).unwrap();
    let open = f.open_draft(&draft.id).unwrap();
    open.try_edit(change).unwrap();
    (draft, open)
}

fn deleted(open: &OpenDraft) -> Vec<String> {
    open.deletions().unwrap().into_iter().map(|row| row.id).collect()
}

fn body(open: &OpenDraft, id: &str) -> String {
    open.try_read(|r| note::read(r, id, 1, usize::MAX)).unwrap().text
}

/// The yes would write its words into the other note again.
#[test]
fn a_merged_note_the_person_has_deleted_refuses_the_draft() {
    let f = notes();
    let (draft, _) = drafted(&f, |e| merge(e, &["a"], "Idee"));
    f.freeze_draft(&draft.id).unwrap();
    f.user(|e| e.delete(Table::Note, "a"));
    let DraftFault::Conflicts { rows, .. } = fault(f.commit_draft(&draft.id, 1)) else { panic!("another fault") };
    assert_eq!(rows.iter().map(|row| (row.table, row.id.as_str())).collect::<Vec<_>>(), [(Table::Note, "a")]);
    assert_eq!(f.column(Table::Note, "Idee", "body"), "Text von Idee");
}

#[test]
fn merging_keeps_every_word_and_deletes_nothing() {
    let f = notes();
    let (draft, open) = drafted(&f, |e| merge(e, &["a", "b", "c"], "Idee"));
    let expected = "Text von Idee\n\n# Kuchen\n3 Eier\n\n## Backen: *Tipps*\n\n  Ofen vorheizen\n\n- [ ] Form\n\n## Leer";
    assert_eq!(body(&open, "Idee"), expected);
    let names: Vec<String> = open.try_read(|r| tags::of(r, Owner::Note, "Idee")).unwrap().into_iter().map(|tag| tag.name).collect();
    assert_eq!(names, ["Eilig", "Süß"]);
    assert_eq!(deleted(&open), [""; 0]);
    f.freeze_draft(&draft.id).unwrap();
    // the preview asks when nothing can change any more
    let open = f.open_draft(&draft.id).unwrap();
    assert_eq!(deleted(&open), [""; 0]);
    let start = picture(&f);
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(f.column(Table::Note, "Idee", "body"), expected);
    assert!(f.read(|r| r.get(Table::Note, "a")).unwrap().is_none());
    f.undo(&draft.step_id).unwrap();
    assert_eq!(picture(&f), start, "undo brings the notes back as they were");
}

#[test]
fn a_merged_note_whose_words_go_is_deleted() {
    type Change<'a> = &'a dyn Fn(&mut Edit) -> refusal::Result<()>;
    // a note in the middle counts with the text it had before the step, without what it took in
    let after: [(&str, Change, &[&str]); 12] = [
        ("around it", &|e| note::replace(e, "Idee", "Text von Idee", "Vorweg: Text von Idee.").and(note::append(e, "Idee", "Ende")), &[]),
        ("the text that was there first", &|e| note::replace(e, "Idee", "Text von Idee", "Neu"), &["Idee"]),
        ("the title that was there first", &|e| note::rename(e, "Idee", "Plan").and(note::replace(e, "Idee", "Text von Idee", "Text")), &["Idee"]),
        ("a new title, with the old one in the text", &|e| note::rename(e, "Idee", "Plan"), &[]),
        ("the blank lines", &|e| note::replace(e, "Idee", "3 Eier\n\n## Backen", "3 Eier\n## Backen"), &[]),
        ("the text", &|e| note::replace(e, "Idee", "3 Eier", "Eier"), &["a"]),
        ("in a word", &|e| note::replace(e, "Idee", "# Kuchen\n3 Eier", "# Kuchen\n3 Eiern"), &["a"]),
        ("the title", &|e| note::replace(e, "Idee", "Backen: *Tipps*", "Tipps"), &["b"]),
        ("the title is that of the note now", &|e| note::replace(e, "Idee", "Backen: *Tipps*", "Tipps").and(note::rename(e, "Idee", "Backen: *Tipps*")), &[]),
        ("everything", &|e| note::delete(e, "Idee"), &["Idee", "a", "b"]),
        ("into another", &|e| merge(e, &["Idee"], "Brüche"), &[]),
        ("into another, and there the text", &|e| merge(e, &["Idee"], "Brüche").and(note::replace(e, "Brüche", "Ofen", "Herd")), &["b"]),
    ];
    for (what, change, expected) in after {
        let f = notes();
        let (_, open) = drafted(&f, |e| merge(e, &["a", "b"], "Idee"));
        open.try_edit(change).unwrap();
        let mut ids = deleted(&open);
        ids.sort();
        assert_eq!(ids, expected, "{what}");
    }
}

#[test]
fn a_short_text_does_not_stand_in_another_word() {
    let alone = [("3", true), ("(3)", true), ("30, 13, 3", true), ("33 3", true), ("30 Eier", false), ("13", false), ("133", false), ("ä3", false), ("", false)];
    let cases = alone.map(|(text, stands)| ("3", text, stands)).into_iter().chain([("3 3", "33 3 3", true), ("3 3", "33 3", false)]);
    for (body, text, stands) in cases {
        let f = notes();
        f.user(|e| e.insert(Table::Note, row(json!({"id": "z", "title": "Zahl", "body": body}))));
        let (_, open) = drafted(&f, |e| merge(e, &["z"], "Idee").and(note::replace(e, "Idee", &format!("## Zahl\n\n{body}"), &format!("## Zahl\n\n{text}"))));
        assert_eq!(deleted(&open).is_empty(), stands, "{body} in {text}");
    }
}

/// What counts is the text the person had, not what the step made of it before it merged the note.
#[test]
fn a_note_rewritten_before_the_merge_is_deleted() {
    let f = notes();
    let (_, open) = drafted(&f, |e| note::replace(e, "b", "Ofen vorheizen", "Vorheizen").and(merge(e, &["b"], "Idee")));
    assert_eq!(deleted(&open), ["b"]);
}

/// The words of a note that was deleted and not merged may stand elsewhere by chance.
#[test]
fn only_a_merge_makes_a_merged_note() {
    let f = notes();
    let (_, open) = drafted(&f, |e| note::append(e, "Idee", "# Kuchen\n3 Eier").and(note::delete(e, "a")));
    assert_eq!(open.deletions().unwrap(), [Named { table: Table::Note, id: "a".into(), name: "Kuchen".into() }]);
}

#[test]
fn a_draft_that_only_changes_deletes_nothing() {
    let f = notes();
    let (_, open) = drafted(&f, |e| {
        note::rename(e, "a", "Torte")?;
        note::rewrite(e, "a", 1, 2, "Teig")?;
        note::move_to(e, "b", None)?;
        tags::remove(e, Owner::Note, "a", "Süß")?;
        let new = note::create(e, None, "Entwurf", "")?;
        note::delete(e, &new)
    });
    assert_eq!(deleted(&open), [""; 0]);
}

/// Rewriting is a change, however much of the text is another. Leaving nothing of it is not.
#[test]
fn a_note_that_is_emptied_is_a_loss() {
    let f = notes();
    let (_, open) = drafted(&f, |e| note::rewrite(e, "a", 1, 2, " \n").map(drop));
    assert_eq!(deleted(&open), ["a"]);
}

/// The person hears the name the note has in the preview.
#[test]
fn a_note_that_lost_its_words_is_named_as_it_is_now() {
    let f = notes();
    let (_, open) = drafted(&f, |e| {
        merge(e, &["a"], "Idee")?;
        note::rename(e, "Idee", "Plan")?;
        note::replace(e, "Idee", "Text von Idee", "")
    });
    assert_eq!(open.deletions().unwrap(), [Named { table: Table::Note, id: "Idee".into(), name: "Plan".into() }]);

    // one that the step made had no words before it
    let f = notes();
    let (_, open) = drafted(&f, |e| {
        let new = note::create(e, None, "Alles", "Vorläufig")?;
        merge(e, &["a"], &new)?;
        note::replace(e, &new, "Vorläufig", "")
    });
    assert_eq!(deleted(&open), [""; 0]);
}

#[test]
fn every_other_row_that_goes_is_a_deletion() {
    let f = notes();
    let step = begin_step(&f);
    // also one from before the draft
    f.edit(&step, |e| e.delete(Table::Task, "Dose")).unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    let open = f.open_draft(&draft.id).unwrap();
    open.edit(|e| {
        e.delete(Table::Note, "Brüche")?;
        e.delete(Table::Folder, "Mathe")?;
        e.delete(Table::Tag, "süß")?;
        e.delete(Table::Task, "Milch")?;
        e.delete(Table::Section, "Aldi")?;
        e.delete(Table::List, "Einkauf")
    })
    .unwrap();
    let mut ids = deleted(&open);
    ids.sort();
    assert_eq!(ids, ["Aldi", "Brüche", "Dose", "Einkauf", "Mathe", "Milch", "süß"]);
}

#[test]
fn a_merge_that_does_not_fit_changes_nothing() {
    let f = notes();
    let (_, open) = drafted(&f, |_| Ok(()));
    let start = picture(&open.copy);
    for (ids, into, expected) in [
        (&["a"][..], "weg", Refusal::not_found("into", "weg")),
        (&[], "Idee", Refusal::invalid("ids")),
        (&["a", "weg"], "Idee", Refusal::not_found("ids[1]", "weg")),
        (&["a", "b", "a"], "Idee", Refusal::invalid("ids[2]")),
        (&["a", "Idee"], "Idee", Refusal::invalid("ids[1]")),
    ] {
        match open.try_edit(|e| merge(e, ids, into)) {
            Err(refusal::Error::Refused(refusal)) => assert_eq!(refusal, expected),
            other => panic!("{ids:?}: {other:?}"),
        }
        assert_eq!(picture(&open.copy), start);
    }
    // the refused ones are not remembered either
    open.edit(|e| e.delete(Table::Note, "a")).unwrap();
    assert_eq!(deleted(&open), ["a"]);
}

#[test]
fn merging_needs_a_draft() {
    let f = notes();
    let start = picture(&f);
    let step = begin_step(&f);
    for result in [f.try_edit(&step, |e| merge(e, &["a"], "Idee")), f.try_edit_directly(&step, |e| merge(e, &["a"], "Idee"))] {
        assert!(matches!(result, Err(refusal::Error::Store(Error::Draft(DraftFault::Needed)))), "{result:?}");
    }
    assert_eq!(picture(&f), start);
}
