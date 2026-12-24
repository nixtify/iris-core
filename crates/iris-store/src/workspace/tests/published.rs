//! The versions of the file that are on phones. A script somebody has run is never changed again, a new version is a new
//! script; and a file that version 1 has written opens with every later one, its journal included.

use super::*;
use crate::notes;
use crate::workspace::schema::MIGRATIONS;

/// FNV-1a, because the check only has to notice an edit.
fn checksum(script: &str) -> u64 {
    script.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

#[test]
fn a_published_script_stays_as_it_is() {
    let published = [0x0a7c_da5e_af32_587a, 0x6b8d_725c_8400_b598, 0x4928_8d41_f307_7b03, 0x9b5a_7303_f3ad_2d0c];
    let sums: Vec<u64> = MIGRATIONS.iter().map(|script| checksum(script)).collect();
    assert_eq!(sums, published, "a change goes into a script of its own, with a new version; for that one, add its sum here");
}

/// `testdata/workspace_v1.db` was written by the code of version 1 (commit 9c429d9): the person made folders, notes, a list
/// and a place, then the agent changed several of them in one step. All of it is invented.
#[test]
fn a_file_of_version_1_opens_and_its_last_step_goes_back() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(crate::workspace::FILE);
    std::fs::write(&file, include_bytes!("../../../testdata/workspace_v1.db")).unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    let titles = || {
        let mut notes: Vec<_> = ws.try_read(notes::all).unwrap().into_iter().map(|(n, _)| n.title).collect();
        notes.sort();
        notes
    };
    let milk = || ws.read(|r| r.rows("SELECT id FROM task WHERE title = 'Milch' AND completed_at IS NOT NULL", [], |r| r.get::<_, String>(0))).unwrap().len();
    assert_eq!(titles(), ["Formeln", "Hochbeet", "Radtour an die Elbe", "Schul\u{ad}fest"]);
    assert_eq!((milk(), search(&ws, Table::Note, "schulfest").len()), (1, 1));
    let raw = Connection::open(&file).unwrap();
    assert_sound(&raw);

    let step = ws.latest_step(Origin::Agent, 0, None).unwrap().unwrap();
    let back = ws.undo(&step.id).unwrap();
    assert!(back.lost.is_empty());
    assert_eq!(titles(), ["Bücherliste", "Formeln", "Radtour", "Schul\u{ad}fest"]);
    let tour = ws.try_read(notes::all).unwrap().into_iter().find(|(n, _)| n.title == "Radtour").unwrap();
    assert_eq!((tour.1.as_str(), &tour.0.tags[..], tour.0.pinned), ("- [ ] Karte\n- [ ] Brote", &["draußen".to_string()][..], false));
    assert_eq!((milk(), search(&ws, Table::Note, "flickzeug").len(), search(&ws, Table::Note, "fehlen").len()), (0, 0, 1));
    assert_sound(&raw);
}
