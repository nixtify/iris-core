use super::*;
use crate::entry::EntryKind;
use serde_json::{json, Value};

/// What the app's tests read too.
const SHARED: &str = include_str!("../../../../specs/timer_sequence.json");
const MINUTE: i64 = 60_000;

fn step(name: &str, minutes: i64, wait: bool) -> Step {
    Step { name: name.into(), duration_ms: minutes * MINUTE, wait }
}

fn timer(fields: &Value) -> Entry {
    let mut entry = json!({"id": "t", "kind": "TIMER", "title": "Kochen"});
    entry.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let entry: Entry = serde_json::from_value(entry).unwrap();
    assert!(entry.sequence.is_some(), "no sequence: {fields}");
    entry
}

/// Does what the case says and names what came of it, in the words of the file.
fn carry_out(entry: &mut Entry, case: &Value) -> &'static str {
    let now = case["now"].as_i64().unwrap();
    let changed = |yes| if yes { "changed" } else { "unchanged" };
    match case["do"].as_str().unwrap() {
        "ring" => match entry.catch_up(now) {
            Moved::Not => "not",
            Moved::Step => "step",
            Moved::Waits => "waits",
            Moved::Ended => "ended",
        },
        "pause" => changed(entry.pause(now)),
        "resume" => changed(entry.resume(now)),
        "skip" if entry.skip(now) => "changed",
        "skip" => "ended",
        "extend" => {
            entry.extend(case["more_ms"].as_i64().unwrap(), now);
            "changed"
        }
        "restart" => {
            entry.restart(now);
            "changed"
        }
        other => panic!("unknown: {other}"),
    }
}

#[test]
fn the_cases_shared_with_the_app() {
    let file: Value = serde_json::from_str(SHARED).unwrap();
    let cases = file["cases"].as_array().unwrap();
    assert!(cases.len() > 30);
    for case in cases {
        let mut entry = timer(&case["timer"]);
        let result = carry_out(&mut entry, case);
        assert_eq!((result, &entry), (case["result"].as_str().unwrap(), &timer(&case["after"])), "{}", case["name"]);
        // a pause and its end do not move the sequence, and asking twice changes nothing more
        if case["do"] == "ring" && result != "ended" {
            assert_eq!(entry.catch_up(case["now"].as_i64().unwrap()), Moved::Not, "{}", case["name"]);
        }
    }
}

#[test]
fn what_is_no_sequence_leaves_a_plain_timer_and_the_rest_of_the_list() {
    let file: Value = serde_json::from_str(SHARED).unwrap();
    for broken in file["unreadable"].as_array().unwrap() {
        let list = json!([
            {"id": "a", "kind": "TIMER", "title": "Kochen", "due_at": 5000, "duration_ms": 600_000, "sequence": broken},
            {"id": "b", "kind": "TIMER", "title": "Tee", "due_at": 9000},
        ]);
        let read: Vec<Entry> = serde_json::from_value(list).unwrap_or_else(|e| panic!("{broken}: {e}"));
        assert_eq!((read.len(), &read[0].sequence, read[0].due_at, read[0].duration_ms), (2, &None, Some(5000), 600_000), "{broken}");
        assert_eq!(Sequence::from_json(&broken.to_string()), None, "{broken}");
    }
    assert_eq!(Sequence::from_json("{\"steps\": ["), None);
}

#[test]
fn a_sequence_crosses_as_json_and_a_plain_timer_looks_as_before() {
    let plain = Entry::new("t".into(), EntryKind::Timer, "Tee", 0, "UTC");
    assert!(serde_json::to_value(&plain).unwrap().get("sequence").is_none());
    let mut entry = plain;
    entry.sequence = Some(Sequence::new(vec![step("Nudeln", 10, true), step("", 5, false)], 2).unwrap());
    let json = serde_json::to_value(&entry).unwrap();
    assert_eq!(json["sequence"], json!({"steps": [{"name": "Nudeln", "duration_ms": 600_000, "wait": true}, {"name": "", "duration_ms": 300_000, "wait": false}], "rounds": 2, "at": 0}));
    assert_eq!(serde_json::from_value::<Entry>(json).unwrap(), entry);
}

#[test]
fn the_limits_hold_at_their_edges() {
    let many = |n: usize, minutes: i64| (0..n).map(|_| step("", minutes, false)).collect::<Vec<_>>();
    assert_eq!(Sequence::new(many(1, 5), 3), Err(Limit::TooFewSteps));
    assert_eq!(Sequence::new(many(21, 1), 1), Err(Limit::TooManySteps));
    assert_eq!(Sequence::new(many(2, 1), 21), Err(Limit::TooManySteps));
    assert_eq!(Sequence::new(many(2, 1), 0), Err(Limit::TooManySteps));
    assert_eq!(Sequence::new(many(11, 1), 10), Err(Limit::TooManySteps));
    assert_eq!(Sequence::new(many(5, 1), 20).unwrap().played(), 100);
    assert_eq!(Sequence::new(many(2, 721), 1), Err(Limit::TooLong));
    assert_eq!(Sequence::new(many(2, 720), 1).unwrap().length_ms(), MAX_LENGTH_MS);
    let short = |ms| vec![Step { name: String::new(), duration_ms: ms, wait: false }, step("", 1, false)];
    assert_eq!(Sequence::new(short(9_999), 1), Err(Limit::StepLength));
    assert!(Sequence::new(short(10_000), 1).is_ok());
    assert_eq!(Sequence::new(short(i64::MAX), 20), Err(Limit::StepLength));
}

#[test]
fn it_knows_its_place_and_what_is_ahead() {
    let mut s = Sequence::new(vec![step("Übung", 2, false), step("Pause", 1, true)], 3).unwrap();
    assert_eq!((s.step_number(), s.round(), s.ahead_ms(), s.will_wait()), (1, 1, 7 * MINUTE, true));
    s.at = 3;
    assert_eq!((s.step().name.as_str(), s.step_number(), s.round(), s.ahead_ms(), s.will_wait()), ("Pause", 2, 2, 3 * MINUTE, true));
    // the last step has nothing to wait for
    s.at = 4;
    assert_eq!((s.round(), s.ahead_ms(), s.will_wait()), (3, MINUTE, false));
    s.at = 5;
    assert_eq!((s.ahead_ms(), s.will_wait()), (0, false));
}
