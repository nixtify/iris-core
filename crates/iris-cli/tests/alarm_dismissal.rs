//! The offline dialog about turning an alarm off: the yes concerns the alarm the question was about. Once its time has come
//! it may have been turned off by hand, and the clock app would then take the alarm of the next day. Rather an alarm too
//! many than one too few. The way through a model is in `iris-ffi/tests/agent_alarms.rs`.

use iris_cli::Session;
use iris_core::{AlarmApp, DeviceAction, ReplyKind};
use jiff::Zoned;

fn ms(at: &str) -> i64 {
    format!("{at}[Europe/Berlin]").parse::<Zoned>().unwrap().timestamp().as_millisecond()
}

/// The phone at `now`, whose next alarm is at `next`.
fn phone(s: &Session, now: &str, next: Option<&str>) {
    let mut host = s.host.0.lock().unwrap();
    (host.now_ms, host.next_alarm) = (ms(now), next.map(ms));
}

/// The phone at a moment: the time, the next alarm, whose it is, and whether something rings.
type At<'a> = (&'a str, Option<&'a str>, AlarmApp, bool);

/// Says `request` while the phone is as `then` and, when that is a question, yes while it is as `now`. Returns the first
/// reply, the last one, and what the clock app was asked for.
fn dialog(lang: &str, request: &str, then: At, now: At) -> (String, (ReplyKind, String), Vec<DeviceAction>) {
    let mut s = Session::new(0, "Europe/Berlin", lang);
    let set = |s: &Session, (at, next, app, ringing): At| {
        phone(s, at, next);
        let mut host = s.host.0.lock().unwrap();
        (host.next_app, host.ringing) = (Some(app), ringing);
    };
    set(&s, then);
    let mut reply = s.say(request);
    let first = reply.text.clone();
    if reply.kind == ReplyKind::Question {
        set(&s, now);
        reply = s.say(if lang == "de" { "Ja" } else { "Yes" });
    }
    let device = s.host.0.lock().unwrap().device.clone();
    (first, (reply.kind, reply.text), device)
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

/// Turned off by hand before its time, and the phone names one at another time: the clock app would take tomorrow's at 6:45.
#[test]
fn a_named_alarm_that_the_phone_no_longer_names_is_not_turned_off() {
    let asked = ("2026-11-19T06:39", Some("2026-11-19T06:45"), AlarmApp::Clock, false);
    for (next, app) in [
        (Some("2026-11-19T08:00"), AlarmApp::Clock),
        (Some("2026-11-20T07:00"), AlarmApp::Clock),
        (Some("2026-11-19T08:00"), AlarmApp::Other),
        (Some("2026-11-19T08:00"), AlarmApp::Unknown),
        (TOMORROW, AlarmApp::Clock),
        (TOMORROW, AlarmApp::Unknown),
        (None, AlarmApp::Unknown),
    ] {
        let (_, (kind, text), device) = dialog("de", "Mach den Wecker um 6:45 aus", asked, ("2026-11-19T06:40", next, app, false));
        assert_eq!((kind, device), (ReplyKind::Failed, vec![]), "{next:?}, {app:?}");
        assert!(text.contains("nicht mehr der nächste"), "{text}");
    }
}

#[test]
fn a_yes_does_not_turn_off_an_alarm_that_came_first_since_the_question() {
    let (kind, text, device) = yes_at("de", "Schalte den Wecker aus", "2026-11-19T06:44:10", Some("2026-11-19T06:44:40"));
    assert_eq!((kind, device), (ReplyKind::Failed, vec![]));
    assert!(text.contains("nichts ausgeschaltet"), "{text}");
}

const NEXT: DeviceAction = DeviceAction::DismissAlarm { hour: None, minute: None };
const AT_6_45: DeviceAction = DeviceAction::DismissAlarm { hour: Some(6), minute: Some(45) };
const THIS_ONE: &str = "Schalte den Wecker aus";
const THAT_TIME: &str = "Lösche den Wecker um 6:45";

#[test]
fn while_something_rings_the_question_says_what_else_it_could_hit() {
    let rings = |next, app| ("2026-11-19T06:46", next, app, true);
    let still = |next, app| ("2026-11-19T06:47", next, app, true);
    for (request, next, app, question, asked_for) in [
        (THIS_ONE, TOMORROW, AlarmApp::Clock, "Soll ich den Wecker ausschalten? Falls gerade etwas anderes klingelt, trifft es den nächsten: morgen um 6:45 Uhr.", NEXT),
        (THIS_ONE, None, AlarmApp::Clock, "Soll ich den Wecker ausschalten?", NEXT),
        (THIS_ONE, TOMORROW, AlarmApp::Other, "Soll ich den Wecker ausschalten? Falls gerade etwas anderes klingelt, trifft es den nächsten in deiner Uhr-App. Wann der klingelt, weiß ich nicht.", NEXT),
        (THIS_ONE, TOMORROW, AlarmApp::Unknown, "Soll ich den Wecker ausschalten? Falls gerade etwas anderes klingelt, trifft es den nächsten in deiner Uhr-App. Wann der klingelt, weiß ich nicht.", NEXT),
        (THAT_TIME, TOMORROW, AlarmApp::Clock, "Einen bestimmten Wecker kann ich nicht löschen. Soll ich die Uhr-App bitten, den Wecker um 6:45 Uhr auszuschalten? Falls gerade etwas anderes klingelt, trifft es den nächsten: morgen um 6:45 Uhr.", AT_6_45),
        (THAT_TIME, None, AlarmApp::Clock, "Einen bestimmten Wecker kann ich nicht löschen. Soll ich die Uhr-App bitten, den Wecker um 6:45 Uhr auszuschalten? Falls gerade etwas anderes klingelt, trifft es den nächsten um diese Uhrzeit.", AT_6_45),
    ] {
        let (first, (kind, _), device) = dialog("de", request, rings(next, app), still(next, app));
        assert_eq!((first.as_str(), kind, device), (question, ReplyKind::Done, vec![asked_for]), "{request}, {next:?}, {app:?}");
        // turned off by hand before the yes: tomorrow's stays on
        let (_, (kind, text), device) = dialog("de", request, rings(next, app), ("2026-11-19T06:47", next, app, false));
        assert_eq!((kind, device), (ReplyKind::Failed, vec![]), "{request}, {next:?}, {app:?}");
        assert!(text.contains("klingelt nichts mehr"), "{text}");
    }
}

#[test]
fn a_question_in_the_quiet_says_the_day_and_ends_when_something_rings() {
    let next = |at| ("2026-11-19T06:44", Some(at), AlarmApp::Clock, false);
    for (request, at, question) in [
        (THIS_ONE, "2026-11-19T06:45", "Soll ich den nächsten Wecker um 6:45 Uhr ausschalten?"),
        (THIS_ONE, "2026-11-20T06:45", "Soll ich den nächsten Wecker morgen um 6:45 Uhr ausschalten?"),
        (THAT_TIME, "2026-11-21T06:45", "Soll ich die Uhr-App bitten, den Wecker am Samstag um 6:45 Uhr auszuschalten?"),
        // that this is not the next alarm is all that is known of it
        (THAT_TIME, "2026-11-20T06:30", "Soll ich die Uhr-App bitten, den Wecker um 6:45 Uhr auszuschalten?"),
    ] {
        let (first, (kind, text), device) = dialog("de", request, next(at), ("2026-11-19T06:44:30", Some(at), AlarmApp::Clock, true));
        assert!(first.ends_with(question), "{first}");
        assert_eq!((kind, device), (ReplyKind::Failed, vec![]), "{request}, {at}");
        assert!(text.contains("Inzwischen klingelt etwas"), "{text}");
    }
    let (first, ..) = dialog("en", "Turn off my alarm", next("2026-11-20T06:45"), next("2026-11-20T06:45"));
    assert_eq!(first, "Should I turn off the next alarm tomorrow at 6:45?");
}

#[test]
fn nobody_is_asked_about_an_alarm_that_iris_cannot_turn_off() {
    let quiet = |next, app| ("2026-11-19T06:44", next, app, false);
    let today = Some("2026-11-19T06:45");
    for (request, next, app, says) in [
        (THIS_ONE, None, AlarmApp::Unknown, "meldet mir keinen Wecker"),
        (THAT_TIME, None, AlarmApp::Unknown, "meldet mir keinen Wecker"),
        (THIS_ONE, today, AlarmApp::Other, "klingelt um 6:45 Uhr, aber nicht in deiner Uhr-App"),
        (THIS_ONE, today, AlarmApp::Unknown, "Ich weiß nicht, zu welcher App er gehört"),
        // the time was just named: to ask for it again would lead back here
        (THAT_TIME, today, AlarmApp::Other, "Der Wecker um 6:45 Uhr, den dein Handy als nächsten meldet, ist nicht aus deiner Uhr-App. Ich habe nichts ausgeschaltet. Hast du dort auch einen um diese Zeit, schalte ihn bitte in der Uhr-App aus."),
    ] {
        let (_, (kind, text), device) = dialog("de", request, quiet(next, app), quiet(next, app));
        assert_eq!((kind, device), (ReplyKind::Failed, vec![]), "{request}, {next:?}, {app:?}");
        assert!(text.contains(says), "{text}");
    }
    // the next one is another app's by the yes
    let (_, (kind, _), device) = dialog("de", THIS_ONE, quiet(today, AlarmApp::Clock), quiet(today, AlarmApp::Other));
    assert_eq!((kind, device), (ReplyKind::Failed, vec![]));
    // of an unknown app: the clock app still takes a time
    let (_, (kind, _), device) = dialog("de", THAT_TIME, quiet(today, AlarmApp::Unknown), quiet(today, AlarmApp::Unknown));
    assert_eq!((kind, device), (ReplyKind::Done, vec![AT_6_45]));
}
