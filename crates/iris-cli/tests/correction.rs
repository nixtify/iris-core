//! A correction right after a request (`specs/correction.spec` has the sentences) when something happened in between that
//! nobody said.

use iris_cli::Session;
use iris_core::ReplyKind;

/// Tuesday 2026-11-10, 16:00, Europe/Berlin.
const NOW: i64 = 1_794_322_800_000;

#[test]
fn a_correction_does_not_reach_behind_what_the_app_did_since() {
    let mut s = Session::new(NOW, "Europe/Berlin", "de");
    s.say("Erinnere mich um 18 Uhr an Oma");
    let args = serde_json::json!({"list": "Einkauf", "items": ["Milch"]});
    s.engine.execute("list.add", args.as_object().unwrap(), "de", true);
    let before = s.store.all(None);
    assert_eq!(before.len(), 2, "the entry was not made: {before:?}");
    assert_eq!(s.say("Nein, lieber um 19 Uhr").kind, ReplyKind::Unhandled);
    assert_eq!(s.store.all(None), before);
}
