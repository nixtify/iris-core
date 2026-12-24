//! The app dies in a real process, at the moments a test cannot build from files.

use super::*;
use crate::workspace::draft;
use std::process::Command;

const DIR: &str = "IRIS_STORE_DRAFT_CRASH_DIR";
const WHEN: &str = "IRIS_STORE_DRAFT_CRASH_WHEN";

/// The process that dies; started by the tests below, on its own it does nothing.
#[test]
fn victim() {
    let Some(dir) = std::env::var_os(DIR) else { return };
    let when = std::env::var(WHEN).unwrap();
    let ws = Workspace::open(dir.as_ref()).unwrap();
    if when == "coming back" {
        // the opening above has cleared up already, so do by hand what the next one does
        let step = ws.begin_step(Origin::Agent, Some("zug-1"), "").unwrap();
        ws.edit(&step, |e| task(e, "Brot", "Einkauf", None, None)).unwrap();
        let begun = ws.begin_draft(&step, None).unwrap();
        ws.transact(|tx| {
            draft::bring_back(tx, &begun, &super::super::super::Now { ms: START, zone: jiff::tz::TimeZone::UTC })?;
            eprintln!("dying");
            std::process::abort();
            #[allow(unreachable_code)]
            Ok(())
        })
        .unwrap();
    }
    let step = ws.begin_step(Origin::Agent, Some("zug-1"), "").unwrap();
    ws.edit(&step, |e| task(e, "Brot", "Einkauf", None, None)).unwrap();
    let begun = ws.begin_draft(&step, None).unwrap();
    let open = ws.open_draft(&begun.id).unwrap();
    open.edit(rebuild).unwrap();
    let _ = open.edit(|e| {
        note(e, "halb", None)?;
        eprintln!("dying");
        std::process::abort();
        #[allow(unreachable_code)]
        Ok(())
    });
}

#[test]
fn a_crash_brings_the_earlier_change_back_once() {
    for when in ["building", "coming back"] {
        let f = filled();
        let name = "workspace::tests::draft::crash::victim";
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env(DIR, f.dir.path())
            .env(WHEN, when)
            .output()
            .unwrap();
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("dying"), "{out:?}");
        assert_eq!(files(&f).iter().filter(|name| name.ends_with(".db")).count(), 1);

        let f = f.restart();
        assert_eq!(f.draft_notices().unwrap().iter().map(|n| (n.why, n.changes.back.clone())).collect::<Vec<_>>(), [(Why::Interrupted, vec![named(Table::Task, "Brot")])]);
        assert_eq!(ids(&f, Table::Task).iter().filter(|id| *id == "Brot").count(), 1, "{when}");
        assert_eq!(f.column(Table::Note, "Idee", "title"), "Idee");
        assert_no_trace(&f);
    }
}
