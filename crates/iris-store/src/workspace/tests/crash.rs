//! The app dies in the middle of a change: a real process that aborts, not a rolled back transaction.

use super::*;
use std::process::Command;

const DIR: &str = "IRIS_STORE_CRASH_DIR";

/// The process that dies; started by the test below, on its own it does nothing.
#[test]
fn victim() {
    let Some(dir) = std::env::var_os(DIR) else { return };
    let ws = Workspace::open(dir.as_ref()).unwrap();
    let step = ws.begin_step(Origin::Agent, Some("zug-1"), "").unwrap();
    ws.edit(&step, |e| set(e, Table::Note, "Mathe", json!({"title": "Mathematik"}))).unwrap();
    let _ = ws.edit(&step, |e| {
        // larger than SQLite's page cache, so that part of it reaches the disk before the commit
        for n in 0..8 {
            e.insert(Table::Note, row(json!({"id": format!("halb-{n}"), "title": "halb", "body": "Hafermilch ".repeat(100_000)})))?;
        }
        e.delete(Table::Note, "Mathe")?;
        let wal = std::fs::metadata(std::path::Path::new(&dir).join("workspace.db-wal")).unwrap().len();
        assert!(wal > 1_000_000, "nothing of the change is on the disk yet: {wal}");
        eprintln!("dying");
        std::process::abort();
        #[allow(unreachable_code)]
        Ok(())
    });
}

#[test]
fn a_crash_leaves_whole_changes_that_can_be_undone() {
    let f = fixture();
    f.user(|e| note(e, "Mathe", None));
    let start = picture(&f);

    let name = "workspace::tests::crash::victim";
    let out = Command::new(std::env::current_exe().unwrap()).args(["--exact", name, "--nocapture"]).env(DIR, f.dir.path()).output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("dying"), "{out:?}");

    let f = f.reopen();
    assert_sound(&f.raw());
    assert_eq!(ids(&f, Table::Note), ["Mathe"]);
    assert_eq!(f.column(Table::Note, "Mathe", "title"), "Mathematik", "the change before the crash had landed");
    assert!(search(&f, Table::Note, "Hafermilch").is_empty());

    let step: String = f.raw().query_row("SELECT id FROM step WHERE turn_id = 'zug-1'", [], |r| r.get(0)).unwrap();
    assert_eq!(f.step(&step).unwrap().state, State::Open);
    f.undo(&step).unwrap();
    assert_eq!(picture(&f), start);
}

#[test]
fn a_failed_or_panicking_change_leaves_nothing() {
    let f = fixture();
    f.user(|e| note(e, "Mathe", None));
    let start = picture(&f);
    let step = f.begin_step(Origin::Agent, None, "").unwrap();
    let failed = f.edit(&step, |e| {
        note(e, "Bio", None)?;
        set(e, Table::Note, "gibt es nicht", json!({"title": "x"}))
    });
    assert!(matches!(failed, Err(Error::NoRow { .. })));
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        f.edit(&step, |e| -> Result<()> {
            e.delete(Table::Note, "Mathe")?;
            panic!("on purpose");
        })
    }));
    assert!(panicked.is_err());
    assert_eq!(picture(&f), start);
    f.edit(&step, |e| note(e, "Bio", None)).unwrap();
    assert!(f.end_step(&step).unwrap());
    f.undo(&step).unwrap();
    assert_eq!(picture(&f), start);
}
