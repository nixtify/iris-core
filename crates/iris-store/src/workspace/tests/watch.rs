//! What others hear of a change: which tables it touched, that the file is busy, and what an undo has done.

use super::*;
use crate::workspace::{Named, Reverted, Was};
use iris_core::steps::{Refused, StepStore};
use std::sync::Mutex;
use std::time::Duration;

type Heard = Arc<Mutex<Vec<Vec<Table>>>>;

fn listening(ws: &Workspace) -> Heard {
    let heard = Heard::default();
    let into = heard.clone();
    ws.on_change(move |tables| into.lock().unwrap().push(tables.to_vec()));
    heard
}

fn taken(heard: &Heard) -> Vec<Vec<Table>> {
    std::mem::take(&mut heard.lock().unwrap())
}

#[test]
fn a_change_is_told_once_with_the_tables_it_touched() {
    let f = fixture();
    let heard = listening(&f);
    let (step, _) = f.agent(|e| {
        folder(e, "Schule", None)?;
        note(e, "Mathe", Some("Schule"))?;
        note(e, "Physik", Some("Schule"))
    });
    assert_eq!(taken(&heard), [[Table::Folder, Table::Note]]);
    f.undo(&step).unwrap();
    assert_eq!(taken(&heard), [[Table::Folder, Table::Note]]);
    f.read(|r| r.get(Table::Note, "Mathe")).unwrap();
    f.agent(|_| Ok(()));
    let failed = f.try_step(Origin::Agent, |e| {
        list(e, "Einkauf")?;
        task(e, "Milch", "weg", None, None)
    });
    assert!(failed.is_err());
    assert_eq!(taken(&heard), Vec::<Vec<Table>>::new(), "neither looking nor failing changes anything");
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.agent(|e| -> Result<()> {
        folder(e, "Arbeit", None)?;
        panic!("in the middle")
    })));
    assert!(panicked.is_err());
    f.agent(|e| list(e, "Einkauf"));
    assert_eq!(taken(&heard), [[Table::List]], "and nothing is left over from that");
}

#[test]
fn whoever_hears_of_a_change_can_read_it() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Arc::new(Workspace::open(dir.path()).unwrap());
    let titles = Arc::new(Mutex::new(Vec::new()));
    let (reads, into) = (Arc::downgrade(&ws), titles.clone());
    ws.on_change(move |_| {
        let ws = reads.upgrade().unwrap();
        into.lock().unwrap().push(ws.read(|r| r.rows("SELECT title FROM note", [], |r| r.get::<_, String>(0))).unwrap());
    });
    let step = ws.begin_step(Origin::User, None, "").unwrap();
    ws.edit(&step, |e| note(e, "Mathe", None)).unwrap();
    assert_eq!(*titles.lock().unwrap(), [["Mathe"]]);
}

#[test]
fn a_draft_is_told_when_it_lands() {
    let f = fixture();
    f.agent(|e| note(e, "Mathe", None));
    let heard = listening(&f);
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    f.open_draft(&draft.id).unwrap().edit(|e| folder(e, "Schule", None)).unwrap();
    // only that there is a draft now: what is changed in it is nobody's news
    assert_eq!(taken(&heard), [Vec::<Table>::new()]);
    let frozen = f.freeze_draft(&draft.id).unwrap();
    f.commit_draft(&draft.id, frozen.revision).unwrap();
    assert_eq!(taken(&heard), [vec![], vec![Table::Folder], vec![]]);
}

#[test]
fn a_file_that_another_connection_keeps_is_busy_and_unchanged() {
    let f = fixture();
    let (step, _) = f.agent(|e| note(e, "a", None));
    let open = f.begin_step(Origin::Agent, None, "").unwrap();
    f.lock().busy_timeout(Duration::from_millis(5)).unwrap();
    let other = f.raw();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(matches!(f.begin_step(Origin::Agent, None, ""), Err(Error::Busy)));
    assert!(matches!(f.undo(&step), Err(Error::Busy)));
    let mut ran = false;
    let refused = f.edit(&open, |e| {
        ran = true;
        note(e, "b", None)
    });
    assert!(matches!(refused, Err(Error::Busy)) && !ran, "the lock is taken before anything is read");
    assert_eq!(f.column(Table::Note, "a", "title"), "a", "reading goes on");
    other.execute_batch("ROLLBACK").unwrap();
    f.edit(&open, |e| note(e, "b", None)).unwrap();
}

#[test]
fn an_undo_says_what_is_as_it_was() {
    let f = fixture();
    f.agent(|e| {
        note(e, "alt", None)?;
        note(e, "weg", None)?;
        note(e, "gleich", None)?;
        e.insert(Table::Tag, row(json!({"id": "t", "name": "wichtig", "color": "#ff0000"})))
    });
    let (step, _) = f.agent(|e| {
        set(e, Table::Note, "alt", json!({"title": "neu"}))?;
        set(e, Table::Note, "alt", json!({"title": "neuer"}))?;
        e.delete(Table::Note, "weg")?;
        note(e, "dazu", None)?;
        e.insert(Table::NoteTag, row(json!({"note_id": "gleich", "tag_id": "t"})))
    });
    let mut told: Vec<(String, Was)> = f.undo(&step).unwrap().changes.into_iter().map(|c| (c.row.name, c.was)).collect();
    told.sort_by(|a, b| a.0.cmp(&b.0));
    let was = |name: &str, was| (name.to_string(), was);
    assert_eq!(told, [was("alt", Was::Changed), was("dazu", Was::Created), was("gleich", Was::Changed), was("weg", Was::Deleted)]);
}

#[test]
fn an_undo_with_nothing_left_to_do_says_so() {
    let f = fixture();
    let (step, _) = f.agent(|e| e.insert(Table::Tag, row(json!({"id": "t", "name": "wichtig", "color": "#ff0000"}))));
    f.user(|e| e.delete(Table::Tag, "t"));
    let taken = f.undo(&step).unwrap();
    assert_eq!((taken.changes, taken.lost), (Vec::<Reverted>::new(), Vec::new()));
}

#[test]
fn a_created_row_is_named_as_it_was_when_it_went() {
    let f = fixture();
    let (step, _) = f.agent(|e| note(e, "Mathe", None));
    let row = Named { table: Table::Note, id: "Mathe".into(), name: "Mathe".into() };
    assert_eq!(f.undo(&step).unwrap().changes, [Reverted { row, was: Was::Created }]);
}

/// A long note comes in parts, and what is changed after it was made is changed column by column.
#[test]
fn a_created_row_that_was_changed_after_it_has_its_last_name() {
    for changes in [
        vec![json!({"body": "Zelt"})],
        vec![json!({"pinned": 1}), json!({"body": "Zelt"}), json!({"body": "Zelt\nKarte"})],
        vec![json!({"title": "Packliste"}), json!({"body": "Zelt"})],
    ] {
        let f = fixture();
        let name = if changes[0].get("title").is_some() { "Packliste" } else { "Reise" };
        let (step, _) = f.agent(|e| {
            note(e, "Reise", None)?;
            changes.iter().try_for_each(|change| set(e, Table::Note, "Reise", change.clone()).map(drop))
        });
        let row = Named { table: Table::Note, id: "Reise".into(), name: name.into() };
        assert_eq!(f.undo(&step).unwrap().changes, [Reverted { row, was: Was::Created }]);
    }
}

/// Whoever keeps the file locked, until the first attempt has waited long enough.
static OTHER: Mutex<Option<Connection>> = Mutex::new(None);

#[test]
fn a_step_of_the_agent_is_tried_once_more() {
    let f = fixture();
    let (step, _) = f.agent(|e| note(e, "a", None));
    let keep = || {
        let other = f.raw();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        *OTHER.lock().unwrap() = Some(other);
    };
    let attempts = |handler| f.lock().busy_handler(Some(handler)).unwrap();
    keep();
    attempts(|_| false);
    assert_eq!(StepStore::undo(&f.ws, &step), Err(Refused::new("busy")));
    assert_eq!(StepStore::begin_step(&f.ws), Err(Refused::new("busy")));
    attempts(|_| {
        drop(OTHER.lock().unwrap().take());
        false
    });
    let begun = StepStore::begin_step(&f.ws).unwrap();
    keep();
    StepStore::set_outside(&f.ws, &begun, &json!([1])).unwrap();
    keep();
    StepStore::end_step(&f.ws, &begun).unwrap();
    assert_eq!((f.step(&begun).unwrap().state, f.step(&begun).unwrap().effects), (State::Kept, json!([1])));
    keep();
    assert_eq!(StepStore::undo(&f.ws, &step).unwrap().undone.len(), 1);
}
