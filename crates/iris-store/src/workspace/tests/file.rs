//! The file: opening, versions, settings, and that the schema is what the code believes.

use super::*;
use crate::workspace::schema;

#[test]
fn keeps_everything_across_reopening() {
    let f = fixture();
    let (step, _) = f.agent(|e| {
        folder(e, "Schule", None)?;
        note(e, "Mathe", Some("Schule"))?;
        list(e, "Einkauf")?;
        task(e, "Milch", "Einkauf", None, None)
    });
    let before = picture(&f);
    let f = f.reopen();
    assert_eq!(picture(&f), before);
    assert_eq!(f.step(&step).unwrap().state, State::Kept);
    f.undo(&step).unwrap();
    assert!(picture(&f).0.is_empty());
}

#[test]
fn runs_the_cores_own_sqlite_with_its_settings() {
    let f = fixture();
    let conn = f.lock();
    let pragma = |name: &str| conn.pragma_query_value(None, name, |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(conn.query_row("SELECT sqlite_version()", [], |r| r.get::<_, String>(0)).unwrap(), "3.46.0");
    assert_eq!(pragma("foreign_keys"), 1);
    assert_eq!(pragma("synchronous"), 2);
    assert_eq!(pragma("user_version"), 4);
    assert_eq!(conn.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0)).unwrap(), "wal");
}

/// The references are enforced by SQLite too, not only by the friendlier check before it.
#[test]
fn sqlite_restricts_deleting_a_row_in_use() {
    let f = fixture();
    f.agent(|e| {
        folder(e, "Schule", None)?;
        note(e, "Mathe", Some("Schule"))
    });
    let refused = f.lock().execute("DELETE FROM folder", []).unwrap_err();
    assert_eq!(refused.sqlite_error_code(), Some(rusqlite::ErrorCode::ConstraintViolation));
}

/// With what its last user left in the write-ahead log, too: moving that into the file would be a change.
#[test]
fn leaves_a_file_of_an_unknown_version_alone() {
    for version in [5, -1] {
        let f = fixture();
        f.agent(|e| note(e, "Mathe", None));
        f.raw().pragma_update(None, "user_version", version).unwrap();
        // a copy, as if the app had been killed: closing would empty the log
        let dir = tempfile::tempdir().unwrap();
        let names = [crate::workspace::FILE, "workspace.db-wal"];
        for name in names {
            std::fs::copy(f.dir.path().join(name), dir.path().join(name)).unwrap();
        }
        let files = || names.map(|name| std::fs::read(dir.path().join(name)).unwrap());
        let before = files();
        assert!(!before[1].is_empty());
        match Workspace::open(dir.path()).err() {
            Some(Error::UnknownVersion { found, known: 4 }) => assert_eq!(found, version),
            other => panic!("{other:?}"),
        }
        assert!(files() == before, "version {version}");
    }
}

#[test]
fn several_connections_can_create_and_write_the_file_at_once() {
    let dir = tempfile::tempdir().unwrap();
    std::thread::scope(|s| {
        for t in 0..6 {
            let path = dir.path();
            s.spawn(move || {
                let ws = Workspace::open(path).unwrap();
                for n in 0..5 {
                    let step = ws.begin_step(Origin::User, None, "").unwrap();
                    ws.edit(&step, |e| note(e, &format!("{t}-{n}"), None)).unwrap();
                    assert!(ws.end_step(&step).unwrap());
                }
            });
        }
    });
    let ws = Workspace::open(dir.path()).unwrap();
    assert_eq!(ids(&ws, Table::Note).len(), 30);
    let positions: Vec<i64> = ws.read(|r| r.rows("SELECT DISTINCT position FROM note", [], |r| r.get(0))).unwrap();
    assert_eq!(positions.len(), 30, "no write worked on a stale order");
}

/// The moment the test above only hits by chance: someone else is writing while the new file changes over to WAL.
#[test]
fn opening_a_new_file_waits_for_whoever_is_creating_it() {
    let dir = tempfile::tempdir().unwrap();
    let other = Connection::open(dir.path().join(crate::workspace::FILE)).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    std::thread::scope(|s| {
        let opened = s.spawn(|| Workspace::open(dir.path()).map(drop));
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!opened.is_finished(), "it did not wait: {:?}", opened.join());
        other.execute_batch("ROLLBACK").unwrap();
        opened.join().unwrap().unwrap();
    });
    let mode: String = other.pragma_query_value(None, "journal_mode", |r| r.get(0)).unwrap();
    assert_eq!(mode, "wal");
}

/// `Table` describes the schema by hand; this is what keeps the two equal.
#[test]
fn the_tables_are_described_as_they_are() {
    let f = fixture();
    let raw = f.raw();
    let strings = |sql: &str| -> Vec<String> {
        let mut stmt = raw.prepare(sql).unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    };
    for table in Table::ALL {
        let (shape, name) = (table.shape(), table.name());
        assert_eq!(strings(&format!("SELECT name FROM pragma_table_info('{name}') WHERE name <> 'doc'")), shape.columns, "{name}");
        let mut references = strings(&format!("SELECT \"from\" || ' ' || \"table\" || ' ' || on_delete FROM pragma_foreign_key_list('{name}')"));
        references.sort();
        let mut described: Vec<String> = shape.references.iter().map(|(c, to)| format!("{c} {} RESTRICT", to.name())).collect();
        described.sort();
        assert_eq!(references, described, "{name}");
        assert_eq!(Table::from_name(name), Some(table));
        assert_eq!(super::super::order::group(table, &Row::new()).is_some(), table.has("position"), "{name}");
    }
    let known: Vec<&str> = Table::ALL.iter().map(|t| t.name()).chain(["step", "journal", "meta", "draft"]).collect();
    let tables = strings("SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'table' AND name NOT LIKE 'sqlite_%'");
    let unknown: Vec<&String> = tables.iter().filter(|t| !known.contains(&t.as_str())).collect();
    assert!(unknown.is_empty(), "not journaled: {unknown:?}");
}

#[test]
fn a_query_cannot_write_past_the_journal() {
    let f = fixture();
    f.agent(|e| note(e, "Mathe", None));
    // SQLite calls most of these read-only, because they do not write to the file themselves
    let statements = [
        "DELETE FROM note RETURNING id",
        "WITH x AS (SELECT 1) DELETE FROM note",
        "COMMIT",
        "end",
        " ROLLBACK",
        "/* SELECT */ COMMIT",
        "SAVEPOINT x",
        "ATTACH DATABASE ':memory:' AS x",
        "PRAGMA foreign_keys = OFF",
        "PRAGMA ignore_check_constraints = ON",
        "PRAGMA user_version = 99",
    ];
    for sql in statements {
        let read = f.read(|r| r.rows(sql, [], |_| Ok(())));
        assert!(matches!(read, Err(Error::NotARead(_))), "{sql}: {read:?}");
        let failed = f.try_step(Origin::Agent, |e| {
            note(e, "halb", None)?;
            e.rows(sql, [], |_| Ok(()))
        });
        assert!(matches!(failed, Err(Error::NotARead(_))), "{sql}: {failed:?}");
    }
    assert_eq!(ids(&f, Table::Note), ["Mathe"]);
    assert_eq!(f.lock().pragma_query_value(None, "foreign_keys", |r| r.get::<_, i64>(0)).unwrap(), 1);
    let read = f.read(|r| r.rows("\n  with x(n) AS (SELECT 1) SELECT n FROM x", [], |r| r.get::<_, i64>(0)));
    assert_eq!(read.unwrap(), [1]);
}

#[test]
fn meta_is_kept_and_lands_with_its_edit() {
    let f = fixture();
    let (step, _) = f.agent(|e| {
        folder(e, "Eingang", None)?;
        e.set_meta("inbox", "Eingang")
    });
    let failed = f.try_step(Origin::Agent, |e| {
        e.set_meta("inbox", "x")?;
        e.need(Table::Folder, "x")
    });
    assert!(matches!(failed, Err(Error::NoRow { table: Table::Folder, .. })));
    f.undo(&step).unwrap();
    let f = f.reopen();
    assert_eq!(f.read(|r| r.meta("inbox")).unwrap().as_deref(), Some("Eingang"));
    assert_eq!(f.read(|r| r.meta("other")).unwrap(), None);
}

/// A file as version 2 left it: the index is made anew, and nothing else changes.
#[test]
fn a_file_of_version_2_finds_what_was_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let mut old = Connection::open(dir.path().join(crate::workspace::FILE)).unwrap();
    schema::prepare_with(&mut old, &schema::MIGRATIONS[..2], 1).unwrap();
    old.execute_batch(
        r#"INSERT INTO note(id, title, body, position, created_at, modified_at)
               VALUES ('n', 'Plan', 'Donau' || char(0xAD) || 'dampf', 1024, 1, 2), ('m', 'Brot', 'Hafermilch', 2048, 1, 1);
           INSERT INTO list(id, name, position, created_at, modified_at) VALUES ('l', 'Einkauf', 1024, 1, 1);
           INSERT INTO task(id, list_id, title, remark, position, created_at, modified_at)
               VALUES ('t', 'l', 'Hafer' || char(0x200B) || 'milch', NULL, 1024, 1, 1);
           INSERT INTO step(id, origin, label, at, state) VALUES ('s', 'agent', 'schreiben', 2, 'kept');
           INSERT INTO journal(step_id, seq, table_name, row_id, before, after)
               VALUES ('s', 1, 'note', 'n', '{"body": "leer", "modified_at": 1}', '{"body": "Donau\u00addampf", "modified_at": 2}');"#,
    )
    .unwrap();
    drop(old);
    let ws = Workspace::open(dir.path()).unwrap();
    assert_eq!(search(&ws, Table::Note, "donaudampf"), ["n"]);
    assert_eq!(search(&ws, Table::Note, "milch"), ["m"]);
    assert_eq!(search(&ws, Table::Task, "hafermilch"), ["t"]);
    let raw = Connection::open(dir.path().join(crate::workspace::FILE)).unwrap();
    assert_sound(&raw);
    assert_eq!(ws.read(|r| r.need(Table::Note, "n")).unwrap()["body"], "Donau\u{ad}dampf");
    ws.undo("s").unwrap();
    assert!(search(&ws, Table::Note, "donaudampf").is_empty());
    assert_eq!(search(&ws, Table::Note, "leer"), ["n"]);
    assert_sound(&raw);
}

/// A file as version 3 left it, with a step from then: it gets the table, and that step can still be taken back.
#[test]
fn a_file_of_version_3_can_have_reminders() {
    let dir = tempfile::tempdir().unwrap();
    let mut old = Connection::open(dir.path().join(crate::workspace::FILE)).unwrap();
    schema::prepare_with(&mut old, &schema::MIGRATIONS[..3], 1).unwrap();
    old.execute_batch(
        r#"INSERT INTO list(id, name, position, created_at, modified_at) VALUES ('l', 'Haus', 1024, 1, 1);
           INSERT INTO task(id, list_id, title, due_date, due_time, due_zone, completed_at, position, created_at, modified_at)
               VALUES ('t', 'l', 'Keller', '2027-01-16', '18:00', 'Europe/Berlin', 5, 1024, 1, 5);
           INSERT INTO step(id, origin, label, at, state) VALUES ('s', 'agent', 'erledigen', 5, 'kept');
           INSERT INTO journal(step_id, seq, table_name, row_id, before, after)
               VALUES ('s', 1, 'task', 't', '{"completed_at": null, "modified_at": 1}', '{"completed_at": 5, "modified_at": 5}');"#,
    )
    .unwrap();
    drop(old);
    let ws = Workspace::open(dir.path()).unwrap().with_clock(|| START);
    let raw = Connection::open(dir.path().join(crate::workspace::FILE)).unwrap();
    assert_eq!(raw.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), schema::VERSION);
    assert_sound(&raw);
    ws.undo("s").unwrap();
    assert_eq!(ws.read(|r| r.need(Table::Task, "t")).unwrap()["completed_at"], Value::Null);
    let step = ws.begin_step(Origin::User, None, "").unwrap();
    let id = ws.edit(&step, |e| e.insert(Table::Reminder, row(json!({"task_id": "t", "offset_min": -30, "repeat": ""})))).unwrap();
    assert_eq!(ws.read(|r| r.need(Table::Reminder, &id)).unwrap()["state"], "open");
    assert_sound(&raw);
}
