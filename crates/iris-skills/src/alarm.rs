//! Alarms, through the device's clock app: set one, ask for the next, open the list.
//!
//! A bare hour is taken as said ("um fünf" is 5:00): the user who asks a clock for an alarm at
//! five means the next five on a 24-hour dial, and the reply names the time in full.

mod dismiss;

use crate::data;
use dismiss::{ask_dismiss, dismiss_confirmed, Meant};
use iris_core::actions::Args;
use iris_core::time::{describe, resolve, scan, HalfDay, Repeat, TimeError, TimeExpr};
use iris_core::{AlarmRequest, Cx, HostError, Reply, Skill, Target};
use serde_json::{json, Value};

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
                    let time = clock(cx, hour, minute);
                    let repeat = cx.msg(match args.text("repeat") { Some("daily") => "repeat.daily", Some("weekdays") => "repeat.weekdays", _ => "repeat.weekly" }, &[]);
                    cx.msg("repeating_when", &[("repeat", &repeat), ("time", &time)])
                };
                send(cx, &request, &when)
            }
            "alarm.next" => next(cx),
            "alarm.show" => show(cx),
            "alarm.dismiss" => match cx.target() {
                Some(asked) => dismiss_confirmed(cx, named_time(args), Meant::from_keys(asked)),
                None => ask_dismiss(cx, named_time(args)),
            },
            _ => return None,
        })
    }

    fn resolve(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Result<Target, Box<Reply>>> {
        (action == "alarm.dismiss").then(|| dismiss::resolve(cx, named_time(args)))
    }

    fn handle(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        match intent {
            // "Mach den Wecker um 7 aus" has all that setting one has, and "nicht aus" all that turning it off has
            "set" | "off" | "dismiss" | "delete" if about(cx, "leave").is_some() => Some(Reply::done(cx.msg("left_alone", &[]))),
            "set" => Some(turn_off(cx).unwrap_or_else(|| set(cx))),
            "set.time" => Some(set(cx)),
            "off" => turn_off(cx),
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
                let part = |name: &str| cx.state[name].as_u64().map(|n| n as u8);
                let time = part("hour").zip(part("minute"));
                let asked: Vec<String> = serde_json::from_value(cx.state["meant"].clone()).unwrap_or_default();
                Some(dismiss_confirmed(cx, time, Meant::from_keys(&asked)))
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

/// The time of an alarm the assistant was told, as hour and minute.
fn named_time(args: &Args) -> Option<(u8, u8)> {
    let (hour, minute) = args.text("time")?.split_once(':')?;
    Some((hour.parse().ok()?, minute.parse().ok()?))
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
    let at = cx.host.alarm_state().next;
    match at.and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok()) {
        Some(at) => Reply::done(cx.msg("next", &[("when", &describe(at, &cx.now, cx.lang, false))])),
        None => Reply::done(cx.msg("none", &[])),
    }
    .with_data(upcoming(cx, at))
}

fn show(cx: &mut Cx) -> Reply {
    match cx.host.show_alarms() {
        // the clock app shows its list; Android tells Iris only the next alarm
        Ok(()) => Reply::done(cx.msg("list_opened", &[])).with_data(data::with(json!({"opened": "clock_app"}), upcoming(cx, cx.host.alarm_state().next))),
        Err(error) => no_clock(cx, &error),
    }
}

fn no_clock(cx: &Cx, error: &HostError) -> Reply {
    Reply::failed(cx.msg("no_clock", &[])).with_error(data::host_error(error), json!({}))
}

/// A time as the language writes it.
fn clock(cx: &Cx, hour: u8, minute: u8) -> String {
    cx.lang.format.clock.replace("{h}", &hour.to_string()).replace("{mm}", &format!("{minute:02}"))
}

/// "Mach den Wecker um 7 aus": the question about turning it off, `None` when the sentence asks for something else.
fn turn_off(cx: &mut Cx) -> Option<Reply> {
    let clock = about(cx, "off")?.clock;
    Some(ask_dismiss(cx, clock.map(|c| (c.hour, c.minute))))
}

/// The time in a sentence that asks for `what`, `None` when it asks for something else. What is left of the sentence
/// without the time must be nothing but that request, as the language's expression of that name describes it.
fn about(cx: &Cx, what: &str) -> Option<TimeExpr> {
    let said = cx.rewrite(&cx.utt.norm);
    let words: Vec<&str> = said.split(' ').collect();
    let scan = scan(&words, cx.lang);
    let marker = |i: usize| words.get(i).is_some_and(|w| cx.lang.time.clock_markers.iter().any(|m| m == w));
    // "ab morgen", but not "ab um 7": the word in front of a time belongs to it, unless the time has its own
    let of_time = |i: usize| scan.used[i] || (marker(i) && !marker(i + 1) && scan.used.get(i + 1) == Some(&true));
    let rest: Vec<&str> = (0..words.len()).filter(|i| !of_time(*i)).map(|i| words[i]).collect();
    cx.expr(what)?.is_match(&rest.join(" ")).then_some(scan.expr)
}

/// "nicht auf 7 sondern auf 8": whether the first time in the sentence, the one `scan` takes, is the one not meant.
fn rules_out_time(cx: &Cx) -> bool {
    let Some(said) = cx.expr("not_this_time").and_then(|re| re.captures(&cx.utt.norm)) else { return false };
    let has_time = |part: &str| said.name(part).is_some_and(|m| scan(&m.as_str().split_whitespace().collect::<Vec<_>>(), cx.lang).expr.clock.is_some());
    !has_time("before") && has_time("ruled_out")
}

fn set(cx: &mut Cx) -> Reply {
    let norms = cx.utt.norms();
    // with the time ruled out there is none left to set, and it asks
    let expr: TimeExpr = if rules_out_time(cx) { TimeExpr::default() } else { scan(&norms, cx.lang).expr };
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
        let time = clock(cx, z.hour() as u8, z.minute() as u8);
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
