use super::super::registry;
use super::*;
use jiff::Zoned;
use serde_json::{json, Value};

fn rejected(arguments: Value) -> (Reject, Option<String>) {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
    let r = registry().check(&arguments, &all, &now).unwrap_err();
    (r.reason, r.at)
}

fn at(reason: Reject, at: &str) -> (Reject, Option<String>) {
    (reason, Some(at.to_string()))
}

#[test]
fn a_rejection_names_the_argument() {
    assert_eq!(rejected(json!({"type":"timer.set","seconds":0})), at(Reject::Duration, "seconds"));
    assert_eq!(rejected(json!({"type":"timer.set","seconds":"600"})), at(Reject::Malformed, "seconds"));
    assert_eq!(rejected(json!({"type":"timer.set"})), at(Reject::MissingField, "seconds"));
    assert_eq!(rejected(json!({"type":"timer.set","seconds":600,"colour":"red"})), at(Reject::UnknownField, "colour"));
    assert_eq!(rejected(json!({"type":"device.volume","change":"loud"})), at(Reject::Choice, "change"));
}

#[test]
fn a_rejection_names_the_entry_of_a_plain_list() {
    assert_eq!(rejected(json!({"type":"list.add","list":"Einkauf","items":[{"title":"Milch"},{"title":"Eier\nBrot"}]})), at(Reject::Text, "items[1].title"));
    assert_eq!(rejected(json!({"type":"list.add","list":"Einkauf","items":[{"title":"Milch"},2]})), at(Reject::Malformed, "items[1]"));
    // the list itself is at fault
    assert_eq!(rejected(json!({"type":"list.add","list":"Einkauf","items":[]})), at(Reject::Count, "items"));
    let days = |days: Value| rejected(json!({"type":"reminder.create","title":"Sport","date":"2026-11-19","time":"18:00","days":days}));
    assert_eq!(days(json!(["mon", "tue", "monday"])), at(Reject::Choice, "days[2]"));
    assert_eq!(days(json!(["mon", "mon"])), at(Reject::Malformed, "days[1]"));
    assert_eq!(days(json!([])), at(Reject::Malformed, "days"));
}

#[test]
fn a_moment_that_has_passed_names_the_date_or_the_time_that_is_to_blame() {
    let moment = |date: &str, time: &str| rejected(json!({"type":"reminder.create","title":"Sport","date":date,"time":time}));
    assert_eq!(moment("2026-11-17", "18:00"), at(Reject::Past, "date"));
    assert_eq!(moment("2026-11-18", "13:00"), at(Reject::Past, "time"));
}

#[test]
fn a_rejection_of_the_whole_call_has_no_place() {
    assert_eq!(rejected(json!({"type":"teleport"})), (Reject::UnknownAction, None));
    assert_eq!(rejected(json!([])), (Reject::Malformed, None));
}

#[test]
fn the_name_of_an_unknown_field_is_cut() {
    let (reason, at) = rejected(json!({"type":"timer.set","seconds":600,"# Einkauf für das große Fest am Samstag, bitte alles vom Markt holen\nMilch, Eier":""}));
    assert_eq!((reason, at.unwrap().as_str()), (Reject::UnknownField, "# Einkauf für das große Fest am Samstag, bitte alles vom Markt h"));
}
