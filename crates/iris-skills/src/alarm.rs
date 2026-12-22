//! Alarms, through the device's clock app: set one, ask for the next, open the list.
//!
//! A bare hour is taken as said ("um fünf" is 5:00): the user who asks a clock for an alarm at
//! five means the next five on a 24-hour dial, and the reply names the time in full.

use crate::data;
use iris_core::actions::Args;
use iris_core::time::{describe, resolve, scan, HalfDay, Repeat, TimeError, TimeExpr};
use iris_core::{AlarmRequest, Cx, HostError, Reply, Skill, Target};
use serde_json::{json, Value};

/// How long after its time an alarm is taken to be ringing still. The clock app does not say when one ends; the one of
/// Android silences it after ten minutes unless the user set something else.
const RINGS_MS: i64 = 10 * 60_000;

pub struct Alarm;

impl Skill for Alarm {
    fn manifest(&self) -> &'static str {
        include_str!("../data/alarm/skill.toml")
    }

    fn language(&self, code: &str) -> Option<&'static str> {
        match code {
            "de" => Some(include_str!("../data/alarm/de.toml")),
            "en" => Some(include_str!("../data/alarm/en.toml")),
            _ => None,
        }
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        Some(match action {
            "alarm.set" => {
                let (hour, minute) = args.text("time").and_then(|t| t.split_once(':')).and_then(|(h, m)| Some((h.parse::<u8>().ok()?, m.parse::<u8>().ok()?)))?;
                // with a date the plan resolved the moment; without one it is the next time the clock shows it
                let at = match args.at_ms() {
                    Some(ms) => jiff::Timestamp::from_millisecond(ms).ok()?,
                    None => next_time(&cx.now, hour, minute)?,
                };
                let z = at.to_zoned(cx.now.time_zone().clone());
                let days: Vec<u8> = match args.text("repeat") {
                    Some("daily") => (1..=7).collect(),
                    Some("weekdays") => (1..=5).collect(),
                    Some("weekly") => vec![z.weekday().to_monday_one_offset() as u8],
                    _ => Vec::new(),
                };
                let request = AlarmRequest { at_ms: at.as_millisecond(), hour, minute, days: days.clone() };
                let when = if days.is_empty() {
                    describe(at, &cx.now, cx.lang, false)
                } else {
                    let time = cx.lang.format.clock.replace("{h}", &hour.to_string()).replace("{mm}", &format!("{minute:02}"));
                    let repeat = cx.msg(match args.text("repeat") { Some("daily") => "repeat.daily", Some("weekdays") => "repeat.weekdays", _ => "repeat.weekly" }, &[]);
                    cx.msg("repeating_when", &[("repeat", &repeat), ("time", &time)])
                };
                send(cx, &request, &when)
            }
            "alarm.next" => next(cx),
            "alarm.show" => show(cx),
            "alarm.dismiss" if cx.target().is_some() => dismiss_confirmed(cx)?,
            "alarm.dismiss" => {
                let at = args.text("time").and_then(|t| t.split_once(':')).and_then(|(h, m)| Some((h.parse::<u8>().ok()?, m.parse::<u8>().ok()?)));
                ask_dismiss(cx, at)
            }
            _ => return None,
        })
    }

    /// "Turn my alarm off" means the next one: the question says when that rings, if the phone tells.
    fn resolve(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Result<Target, Box<Reply>>> {
        if action != "alarm.dismiss" || args.text("time").is_some() {
            return None;
        }
        let next = cx.host.next_alarm();
        Some(Ok(Target::new(next_key(next)?, json!({}), json!({"at": data::local(cx, next?)?}))))
    }

    fn handle(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        match intent {
            "set" | "set.time" => Some(set(cx)),
            "next" => Some(next(cx)),
            "dismiss" | "delete" => {
                // a time names the alarm ("Lösche den Wecker für 15 Uhr"); without one it is the next alarm
                let expr = scan(&cx.utt.norms(), cx.lang).expr;
                Some(ask_dismiss(cx, expr.clock.map(|c| (c.hour, c.minute))))
            }
            // neither yes nor no: a new request, the question is dropped
            "dismiss.confirm" if cx.lang.dialog.is_no(&cx.utt.norm) => Some(Reply::done(cx.lang.messages.get("cancelled", &[]))),
            "dismiss.confirm" if !cx.lang.dialog.is_yes(&cx.utt.norm) => None,
            "dismiss.confirm" => {
                let hour = cx.state["hour"].as_u64().map(|h| h as u8);
                let minute = cx.state["minute"].as_u64().map(|m| m as u8);
                Some(dismiss(cx, hour, minute))
            }
            "list" => Some(show(cx)),
            _ => None,
        }
    }
}

/// The next moment the clock shows `hour:minute`: today when it is still ahead, otherwise tomorrow.
fn next_time(now: &jiff::Zoned, hour: u8, minute: u8) -> Option<jiff::Timestamp> {
    let today = now.date().at(hour as i8, minute as i8, 0, 0).to_zoned(now.time_zone().clone()).ok()?;
    let at = if today.timestamp() > now.timestamp() { today } else { now.date().tomorrow().ok()?.at(hour as i8, minute as i8, 0, 0).to_zoned(now.time_zone().clone()).ok()? };
    Some(at.timestamp())
}

/// The next alarm as the key of a target: the phone names it only by its time.
fn next_key(at: Option<i64>) -> Option<Vec<String>> {
    at.map(|ms| vec![ms.to_string()])
}

/// The next alarm as a language model sees it, `at` the time the phone reports: without `next` when it reports none.
fn upcoming(cx: &Cx, at: Option<i64>) -> Value {
    data::known(json!({"next": at.and_then(|ms| data::local(cx, ms))}))
}

/// An alarm the clock app was asked for: when it rings, or at what time and how it repeats.
fn requested(cx: &Cx, request: &AlarmRequest) -> Value {
    let (repeat, days) = match request.days.as_slice() {
        [] => return json!({"at": data::local(cx, request.at_ms)}),
        [1, 2, 3, 4, 5, 6, 7] => ("daily", None),
        [1, 2, 3, 4, 5] => ("weekdays", None),
        days => ("weekly", Some(data::weekdays(days))),
    };
    data::known(json!({"time": data::clock(request.hour, request.minute), "repeat": repeat, "days": days}))
}

fn next(cx: &mut Cx) -> Reply {
    let at = cx.host.next_alarm();
    match at.and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok()) {
        Some(at) => Reply::done(cx.msg("next", &[("when", &describe(at, &cx.now, cx.lang, false))])),
        None => Reply::done(cx.msg("none", &[])),
    }
    .with_data(upcoming(cx, at))
}

fn show(cx: &mut Cx) -> Reply {
    match cx.host.show_alarms() {
        // the clock app shows its list; Android tells Iris only the next alarm
        Ok(()) => Reply::done(cx.msg("list_opened", &[])).with_data(data::with(json!({"opened": "clock_app"}), upcoming(cx, cx.host.next_alarm()))),
        Err(error) => no_clock(cx, &error),
    }
}

fn no_clock(cx: &Cx, error: &HostError) -> Reply {
    Reply::failed(cx.msg("no_clock", &[])).with_error(data::host_error(error), json!({}))
}

/// Dismisses the alarm the question named, as long as it is still the next one. Once it rings it no longer is: the phone
/// then names a later one. The clock app is asked for it by its time, so that an alarm of another time stays when the
/// user has turned this one off by hand. Any other alarm was not in the question, and nothing is dismissed.
fn dismiss_confirmed(cx: &mut Cx) -> Option<Reply> {
    let confirmed: i64 = cx.target()?.first()?.parse().ok()?;
    let next = cx.host.next_alarm();
    if next == Some(confirmed) {
        return Some(dismiss(cx, None, None));
    }
    if (0..RINGS_MS).contains(&(cx.now.timestamp().as_millisecond() - confirmed)) {
        let at = jiff::Timestamp::from_millisecond(confirmed).ok()?.to_zoned(cx.now.time_zone().clone());
        return Some(dismiss(cx, Some(at.hour() as u8), Some(at.minute() as u8)));
    }
    Some(Reply::failed(cx.msg("none", &[])).with_error("not_found", upcoming(cx, next)))
}

fn dismiss(cx: &mut Cx, hour: Option<u8>, minute: Option<u8>) -> Reply {
    let minute = minute.or(hour.map(|_| 0));
    // without a time it is the next alarm; the clock app does not say whether it did it
    let data = data::known(json!({"time": hour.zip(minute).map(|(h, m)| data::clock(h, m)), "confirmed": false}));
    match cx.host.device(&iris_core::DeviceAction::DismissAlarm { hour, minute }) {
        Ok(_) if hour.is_some() => Reply::done(cx.msg("dismissed_at", &[])).with_data(data),
        Ok(_) => Reply::done(cx.msg("dismissed", &[])).with_data(data),
        Err(error) => no_clock(cx, &error),
    }
}

/// Asks before an alarm is dismissed: the question of the alarm skill applies to every way of asking, unless the user
/// already confirmed it before the assistant called the tool.
fn ask_dismiss(cx: &mut Cx, at: Option<(u8, u8)>) -> Reply {
    if cx.confirmed() {
        return dismiss(cx, at.map(|a| a.0), at.map(|a| a.1));
    }
    cx.ask("dismiss.confirm", json!({ "hour": at.map(|a| a.0), "minute": at.map(|a| a.1) }));
    Reply::question(match at {
        Some((h, m)) => {
            let time = cx.lang.format.clock.replace("{h}", &h.to_string()).replace("{mm}", &format!("{m:02}"));
            cx.msg("dismiss_ask_at", &[("time", &time)])
        }
        None => cx.msg("dismiss_ask", &[]),
    })
    .with_error("needs_confirmation", data::known(json!({"time": at.map(|(h, m)| data::clock(h, m))})))
}

fn set(cx: &mut Cx) -> Reply {
    let norms = cx.utt.norms();
    let expr: TimeExpr = scan(&norms, cx.lang).expr;
    let resolved = match resolve(&expr, &cx.now, HalfDay::AsSaid) {
        Ok(r) => r,
        Err(error) => {
            let key = if matches!(error, TimeError::Missing) { "ask_time" } else { "time_unclear" };
            cx.ask("set.time", json!({}));
            return Reply::question(cx.msg(key, &[]));
        }
    };
    let z = resolved.at.to_zoned(cx.now.time_zone().clone());
    // a repeating alarm is one the clock app repeats on these weekdays (Monday = 1)
    let days: Vec<u8> = match &resolved.repeat {
        Some(Repeat::Daily) => (1..=7).collect(),
        Some(Repeat::Weekdays) => (1..=5).collect(),
        Some(Repeat::Weekly) => vec![z.weekday().to_monday_one_offset() as u8],
        _ => Vec::new(),
    };
    let request = AlarmRequest { at_ms: resolved.at.as_millisecond(), hour: z.hour() as u8, minute: z.minute() as u8, days: days.clone() };
    let when = if days.is_empty() {
        describe(resolved.at, &cx.now, cx.lang, false)
    } else {
        let time = cx.lang.format.clock.replace("{h}", &z.hour().to_string()).replace("{mm}", &format!("{:02}", z.minute()));
        let repeat = match &resolved.repeat {
            Some(Repeat::Daily) => cx.msg("repeat.daily", &[]),
            Some(Repeat::Weekdays) => cx.msg("repeat.weekdays", &[]),
            _ => cx.msg("repeat.weekly", &[]),
        };
        cx.msg("repeating_when", &[("repeat", &repeat), ("time", &time)])
    };
    send(cx, &request, &when)
}

/// Hands the alarm to the clock app and says what is known: set (confirmed), handed over (no receipt) or not possible.
fn send(cx: &mut Cx, request: &AlarmRequest, when: &str) -> Reply {
    match cx.host.set_alarm(request) {
        Ok(confirmed) => {
            let text = cx.msg(if confirmed { "set" } else { "handed_over" }, &[("when", when)]);
            Reply::done(text).with_data(data::with(requested(cx, request), json!({"confirmed": confirmed})))
        }
        Err(error) => no_clock(cx, &error),
    }
}
