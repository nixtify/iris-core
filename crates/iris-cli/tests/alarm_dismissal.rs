//! The offline dialog about turning an alarm off: the yes concerns the alarm the question was about. Once its time has come
//! it may have been turned off by hand, and the clock app would then take the alarm of the next day. Rather an alarm too
//! many than one too few. The way through a model is in `iris-ffi/tests/agent_targets.rs`.

use iris_cli::Session;
use iris_core::{AlarmRequest, DeviceAction, ReplyKind};
use jiff::Zoned;

fn ms(at: &str) -> i64 {
    format!("{at}[Europe/Berlin]").parse::<Zoned>().unwrap().timestamp().as_millisecond()
}

/// The phone at `now`, whose next alarm is at `next`.
fn phone(s: &Session, now: &str, next: Option<&str>) {
    let mut host = s.host.0.lock().unwrap();
    host.now_ms = ms(now);
    host.alarms = next.map(|at| AlarmRequest { at_ms: ms(at), hour: 6, minute: 45, days: (1..=7).collect() }).into_iter().collect();
}

/// Says `request` on Thursday at 06:44, a minute before the daily alarm, and yes at `now`, when the phone names `next`.
/// Returns the reply and what the clock app was asked for.
fn yes_at(lang: &str, request: &str, now: &str, next: Option<&str>) -> (ReplyKind, String, Vec<DeviceAction>) {
    let mut s = Session::new(0, "Europe/Berlin", lang);
    phone(&s, "2026-11-19T06:44", Some("2026-11-19T06:45"));
    assert_eq!(s.say(request).kind, ReplyKind::Question, "{request}");
    phone(&s, now, next);
    let reply = s.say(if lang == "de" { "Ja" } else { "Yes" });
    let device = s.host.0.lock().unwrap().device.clone();
    (reply.kind, reply.text, device)
}

const TOMORROW: Option<&str> = Some("2026-11-20T06:45");

#[test]
fn a_yes_before_the_alarm_turns_it_off() {
    let next = DeviceAction::DismissAlarm { hour: None, minute: None };
    let at_time = DeviceAction::DismissAlarm { hour: Some(6), minute: Some(45) };
    for (request, asked_for) in [("Schalte den Wecker aus", next), ("Lösche den Wecker um 6:45", at_time)] {
        let (kind, _, device) = yes_at("de", request, "2026-11-19T06:44:30", Some("2026-11-19T06:45"));
        assert_eq!((kind, device), (ReplyKind::Done, vec![asked_for]), "{request}");
    }
}

#[test]
fn a_yes_after_the_alarm_does_not_turn_off_the_one_of_the_next_day() {
    for request in ["Schalte den Wecker aus", "Lösche den Wecker um 6:45"] {
        for (now, next) in [("2026-11-19T06:45", TOMORROW), ("2026-11-19T06:46", None), ("2026-11-19T06:46", Some("2026-11-19T06:55"))] {
            let (kind, text, device) = yes_at("de", request, now, next);
            assert_eq!((kind, device), (ReplyKind::Failed, vec![]), "{request}, {now}, {next:?}");
            assert!(text.contains("6:45") && text.contains("nichts ausgeschaltet"), "{text}");
        }
    }
    let (kind, text, device) = yes_at("en", "Turn off my alarm", "2026-11-19T06:46", TOMORROW);
    assert_eq!((kind, device), (ReplyKind::Failed, vec![]));
    assert!(text.contains("6:45") && text.contains("not turned anything off"), "{text}");
}

#[test]
fn a_yes_does_not_turn_off_an_alarm_that_came_first_since_the_question() {
    let (kind, text, device) = yes_at("de", "Schalte den Wecker aus", "2026-11-19T06:44:10", Some("2026-11-19T06:44:40"));
    assert_eq!((kind, device), (ReplyKind::Failed, vec![]));
    assert!(text.contains("nichts ausgeschaltet"), "{text}");
}
