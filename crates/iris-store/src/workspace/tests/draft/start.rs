//! What a start of the app finds of a draft: its row, its file, both or half of them.

use super::*;
use crate::workspace::{draft::Limits, schema};

#[test]
fn a_preview_survives_a_restart() {
    let f = filled();
    let draft = previewed(&f, rebuild);
    let result = picture(&f.open_draft(&draft.id).unwrap().copy);
    let f = f.restart();
    assert_eq!(f.draft_notices().unwrap(), []);
    assert_eq!(f.draft().unwrap().as_ref(), Some(&draft));
    f.pass(8 * 60 * 60 * 1000);
    f.commit_draft(&draft.id, 1).unwrap();
    assert_eq!(picture(&f), result);
}

/// The app died after the commit and before it deleted the file.
#[test]
fn a_file_without_a_row_is_deleted() {
    let f = filled();
    let draft = previewed(&f, rebuild);
    let path = file(&f, &format!("{}.db", draft.id));
    let copy = std::fs::read(&path).unwrap();
    f.commit_draft(&draft.id, 1).unwrap();
    let result = picture(&f);
    std::fs::write(&path, copy).unwrap();
    let f = f.restart();
    assert_eq!(picture(&f), result);
    assert_eq!(f.draft_notices().unwrap(), []);
    assert_no_trace(&f);
}

/// The app died while it copied, or before it wrote the row. The open draft is another one.
#[test]
fn half_a_copy_is_deleted_and_the_open_draft_is_not() {
    let f = filled();
    let draft = previewed(&f, rebuild);
    for name in ["x.db.tmp", "x.db.tmp-journal", "x.db"] {
        std::fs::write(file(&f, name), "halb").unwrap();
    }
    let f = f.restart();
    assert_eq!(files(&f), [format!("{}.db", draft.id)]);
    f.commit_draft(&draft.id, 1).unwrap();
}

/// A broadcast receiver opens the workspace while the agent is at work.
#[test]
fn opening_the_workspace_again_leaves_a_draft_alone() {
    let f = filled();
    let draft = begun(&f, rebuild);
    let second = open(&f.dir, &f.now);
    assert_eq!(second.draft().unwrap().as_ref(), Some(&draft));
    assert_eq!(second.draft_notices().unwrap(), []);
    f.freeze_draft(&draft.id).unwrap();
    second.commit_draft(&draft.id, 1).unwrap();
    assert_no_trace(&f);
}

/// Someone holds the write lock when the app starts. The workspace opens, and the next draft clears up first.
#[test]
fn what_a_start_cannot_clear_up_the_next_draft_does() {
    let f = filled();
    let old = begun(&f, rebuild);
    std::fs::remove_file(file(&f, &format!("{}.db", old.id))).unwrap();
    f.raw().execute_batch("CREATE TRIGGER stop BEFORE DELETE ON draft BEGIN SELECT RAISE(ABORT, 'stop'); END").unwrap();
    let f = f.restart();
    assert_eq!(f.draft().unwrap(), Some(old));
    let step = begin_step(&f);
    assert!(matches!(f.begin_draft(&step, None), Err(Error::Sqlite(_))));
    f.raw().execute_batch("DROP TRIGGER stop").unwrap();
    f.begin_draft(&step, None).unwrap();
    assert_eq!(f.draft_notices().unwrap().len(), 1);
}

#[test]
fn no_space_for_the_copy_changes_nothing() {
    let mut f = filled();
    let step = begin_step(&f);
    f.edit(&step, |e| task(e, "Brot", "Einkauf", None, None)).unwrap();
    let before = picture(&f);
    f.ws.limits.pages = Some(45);
    f.user(|e| e.insert(Table::Note, row(json!({"id": "lang", "title": "lang", "body": "Hafermilch ".repeat(20_000)}))));
    assert_eq!(fault(f.begin_draft(&step, None)), DraftFault::NoSpace);
    assert_no_trace(&f);
    f.user(|e| e.delete(Table::Note, "lang"));
    assert_eq!(picture(&f), before);
    f.ws.limits.pages = Some(400);
    let draft = f.begin_draft(&step, None).unwrap();
    let written = f.open_draft(&draft.id).unwrap().edit(|e| e.insert(Table::Note, row(json!({"title": "x", "body": "Hafermilch ".repeat(200_000)}))));
    assert_eq!(fault(written), DraftFault::NoSpace, "also while it is built");
    f.ws.limits = Limits::default();
    f.open_draft(&draft.id).unwrap().edit(rebuild).unwrap();
}

/// A file as version 1 left it, with a step in its journal.
#[test]
fn a_file_of_version_1_gets_the_table_and_keeps_its_undo() {
    let dir = tempfile::tempdir().unwrap();
    let old = Connection::open(dir.path().join(crate::workspace::FILE)).unwrap();
    old.execute_batch(include_str!("../../schema_v1.sql")).unwrap();
    old.execute_batch(
        r#"INSERT INTO folder(id, name, position, created_at, modified_at) VALUES ('f', 'Schule', 1024, 1, 1);
           INSERT INTO note(id, folder_id, title, body, position, created_at, modified_at) VALUES ('n', 'f', 'Plan', 'Hafermilch', 1024, 1, 2);
           INSERT INTO step(id, origin, label, at, state) VALUES ('s', 'agent', 'umbenennen', 2, 'kept');
           INSERT INTO journal(step_id, seq, table_name, row_id, before, after)
               VALUES ('s', 1, 'note', 'n', '{"title": "Idee", "modified_at": 1}', '{"title": "Plan", "modified_at": 2}');
           PRAGMA user_version = 1;"#,
    )
    .unwrap();
    drop(old);
    let ws = Workspace::open(dir.path()).unwrap();
    assert_eq!(ws.draft().unwrap(), None);
    assert_eq!(search(&ws, Table::Note, "milch"), ["n"]);
    ws.undo("s").unwrap();
    assert_eq!(ws.read(|r| r.need(Table::Note, "n")).unwrap()["title"], "Idee");
    let step = ws.begin_step(Origin::Agent, None, "").unwrap();
    ws.begin_draft(&step, None).unwrap();
}

/// An update of the app that changes the schema, here by a column, ends an open preview.
#[test]
fn a_migration_ends_a_draft_and_brings_the_earlier_changes_back() {
    let f = filled();
    let step = begin_step(&f);
    f.edit(&step, |e| task(e, "Brot", "Einkauf", None, None)).unwrap();
    let draft = f.begin_draft(&step, None).unwrap();
    f.open_draft(&draft.id).unwrap().edit(rebuild).unwrap();
    f.freeze_draft(&draft.id).unwrap();
    let Fixture { ws, dir, .. } = f;
    drop(ws);
    let path = dir.path().join(crate::workspace::FILE);
    let mut conn = Connection::open(&path).unwrap();
    let next = [include_str!("../../schema_v1.sql"), include_str!("../../schema_v2.sql"), "ALTER TABLE task ADD COLUMN icon TEXT NOT NULL DEFAULT ''"];
    schema::prepare_with(&mut conn, &next, START).unwrap();
    let ws = Workspace::over(conn);
    assert_eq!(ws.draft().unwrap(), None);
    let notices = ws.draft_notices().unwrap();
    assert_eq!((notices.len(), notices[0].why, &notices[0].changes.back), (1, Why::Outdated, &vec![named(Table::Task, "Brot")]));
    assert_eq!(ws.read(|r| r.need(Table::Note, "Idee")).unwrap()["title"], "Idee", "nothing of the draft itself");
    assert!(ids(&ws, Table::Task).contains(&"Brot".into()));
    // run again, it has nothing to do
    schema::prepare_with(&mut Connection::open(&path).unwrap(), &next, START).unwrap();
    assert_eq!(ws.draft_notices().unwrap().len(), 1);
}
