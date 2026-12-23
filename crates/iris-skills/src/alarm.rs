//! Alarms, through the device's clock app: set one, ask for the next, open the list.
//!
//! A bare hour is taken as said ("um fünf" is 5:00): the user who asks a clock for an alarm at
//! five means the next five on a 24-hour dial, and the reply names the time in full.

use crate::data;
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
                Some(confirmed) => {
                    let due = confirmed.first().and_then(|ms| ms.parse().ok());
                    dismiss_confirmed(cx, named_time(args), due)
                }
                None => ask_dismiss(cx, named_time(args)),
            },
            _ => return None,
        })
    }

    /// "Turn my alarm off" means the next one: the question says when that rings, if the phone tells. For a time the user
    /// named it does not say the day: whether the alarm of that time rings today, the phone does not tell.
    fn resolve(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Result<Target, Box<Reply>>> {
        if action != "alarm.dismiss" {
            return None;
        }
        let time = named_time(args);
        let due = due(cx, time);
        let at = due.filter(|_| time.is_none()).and_then(|ms| data::local(cx, ms));
        // without a key the phone named no alarm, and one it names after the yes was not in the question
        Some(Ok(Target::new(due.iter().map(i64::to_string).collect(), json!({}), data::known(json!({"at": at})))))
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
                let (time, due) = (part("hour").zip(part("minute")), cx.state["due"].as_i64());
                Some(dismiss_confirmed(cx, time, due))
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

/// When the alarm a question is about rings: the next time the clock shows `time`, or the phone's next alarm. The phone
/// names an alarm only by this moment, so this is what tells it from others.
fn due(cx: &Cx, time: Option<(u8, u8)>) -> Option<i64> {
    match time {
        Some((hour, minute)) => next_time(&cx.now, hour, minute).map(|at| at.as_millisecond()),
        None => cx.host.next_alarm(),
    }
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

/// Dismisses the alarm the user said yes to: the one at `time`, or the next one. `due` is when it rings, as [`due`] said
/// for the question. Once that has passed it may be ringing or already turned off by hand. The core cannot tell which, and
/// after the second the clock app would take the alarm of the next day. So nothing is dismissed then, nor when another
/// alarm is the next one by now: rather an alarm too many than one too few. The model learns why.
fn dismiss_confirmed(cx: &mut Cx, time: Option<(u8, u8)>, due: Option<i64>) -> Reply {
    let next = cx.host.next_alarm();
    let has_come = due.is_some_and(|at| at <= cx.now.timestamp().as_millisecond());
    let still_meant = if time.is_some() { due.is_some() } else { due == next };
    if still_meant && !has_come {
        return dismiss(cx, time.map(|t| t.0), time.map(|t| t.1));
    }
    let at = due.and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok()).map(|at| at.to_zoned(cx.now.time_zone().clone()));
    let text = match at.filter(|_| has_come) {
        Some(at) => cx.msg("dismiss_too_late", &[("time", &clock(cx, at.hour() as u8, at.minute() as u8))]),
        None => cx.msg("dismiss_other_next", &[]),
    };
    let which = match time {
        Some((hour, minute)) => json!({"time": data::clock(hour, minute)}),
        None => json!({"at": due.and_then(|ms| data::local(cx, ms))}),
    };
    let why = json!({"dismissed": false, "may_be_ringing": has_come.then_some(true)});
    Reply::failed(text).with_error("not_found", data::with(data::with(data::known(which), why), upcoming(cx, next)))
}

/// A time as the language writes it.
fn clock(cx: &Cx, hour: u8, minute: u8) -> String {
    cx.lang.format.clock.replace("{h}", &hour.to_string()).replace("{mm}", &format!("{minute:02}"))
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
    cx.ask("dismiss.confirm", json!({ "hour": at.map(|a| a.0), "minute": at.map(|a| a.1), "due": due(cx, at) }));
    Reply::question(match at {
        Some((h, m)) => cx.msg("dismiss_ask_at", &[("time", &clock(cx, h, m))]),
        None => cx.msg("dismiss_ask", &[]),
    })
    .with_error("needs_confirmation", data::known(json!({"time": at.map(|(h, m)| data::clock(h, m))})))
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
