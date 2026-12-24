//! Turning an alarm off: which one is meant, the question, and the yes.
//!
//! The phone names an alarm only by when it rings, and only the next one of all apps. The clock app takes two requests,
//! "the next one" and "the one at this time", and turns off the alarm of the next day when the one of today is already
//! off. So the yes counts only for what the question was about, in the state it was in: rather an alarm too many than one
//! too few.

use super::{clock, hidden, next_time, no_clock};
use crate::data;
use iris_core::time::describe;
use iris_core::{AlarmApp, AlarmState, Cx, DeviceAction, Reply, Target};
use serde_json::{json, Value};

/// An hour and a minute the user named.
type Time = Option<(u8, u8)>;

/// What a question about turning an alarm off is about. After the yes it is looked at again, and must be the same.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Meant {
    /// When the alarm rings that the clock app would turn off: the phone's next one, or the next time the clock shows the
    /// time the user named. `None`: nobody knows, which is enough only while one rings.
    pub due: Option<i64>,
    /// The phone named the alarm at `due`, and so did the question. Otherwise `due` only follows from the time the user named.
    pub told: bool,
    /// Something rings: then that is meant, and `due` is what the request takes when it was no alarm.
    pub ringing: bool,
    /// While something rings: the phone's next alarm is not surely the clock app's, or hidden behind a timer of Iris, and the
    /// question says that when that one's rings is not known.
    pub foreign: bool,
}

const TOLD: &str = "told";
const RINGING: &str = "ringing";
const FOREIGN: &str = "foreign";

impl Meant {
    fn keys(&self) -> Vec<String> {
        let marks = [(self.told, TOLD), (self.ringing, RINGING), (self.foreign, FOREIGN)].into_iter().filter(|(is, _)| *is).map(|(_, mark)| mark.to_string());
        self.due.map(|ms| ms.to_string()).into_iter().chain(marks).collect()
    }

    pub(super) fn from_keys(keys: &[String]) -> Self {
        let has = |mark: &str| keys.iter().any(|key| key == mark);
        Self { due: keys.iter().find_map(|key| key.parse().ok()), told: has(TOLD), ringing: has(RINGING), foreign: has(FOREIGN) }
    }

    /// Whether the yes to a question about `asked` still counts now that this is meant. An alarm the phone named must still be
    /// named: turned off by hand it is gone, while the next time the clock shows its hour and minute stays the same moment.
    fn is_still(&self, asked: &Self) -> bool {
        (self.told || !asked.told) && *self == Self { told: self.told, ..*asked }
    }
}

/// Why there is nothing to ask about.
enum Nothing {
    /// The phone names no alarm. Whether every clock app tells it of its alarms is not known, so none may still be set.
    Reported,
    /// A timer of Iris comes first, and the phone tells of no alarm after it.
    Hidden,
    /// The next alarm is not, or not surely, one of the clock app, which would turn off its own next one instead.
    OfTheClockApp,
}

/// The phone's next alarm when it is the one the clock app would turn off for `time`.
fn known(cx: &Cx, state: &AlarmState, time: Time) -> Option<i64> {
    state.next.filter(|ms| state.next_app == AlarmApp::Clock && (time.is_none() || shows(cx, *ms, time)))
}

/// Whether the clock shows `time` at `ms`.
fn shows(cx: &Cx, ms: i64, time: Time) -> bool {
    let at = jiff::Timestamp::from_millisecond(ms).ok().map(|at| at.to_zoned(cx.now.time_zone().clone()));
    time.is_some() && at.map(|at| (at.hour() as u8, at.minute() as u8)) == time
}

fn meant(cx: &Cx, state: &AlarmState, time: Time) -> Result<Meant, Nothing> {
    if !state.ringing {
        match (state.next, time) {
            // the clock app looks for the time among its own alarms, which the phone may only not show
            (None, Some(_)) if state.hidden => {}
            (None, None) if state.hidden => return Err(Nothing::Hidden),
            (None, _) => return Err(Nothing::Reported),
            (Some(_), None) if state.next_app != AlarmApp::Clock => return Err(Nothing::OfTheClockApp),
            // whose it is may be unknown here, for the same reason
            (Some(next), Some(_)) if state.next_app == AlarmApp::Other && shows(cx, next, time) => return Err(Nothing::OfTheClockApp),
            _ => {}
        }
    }
    let next_of_that_time = || time.and_then(|(hour, minute)| next_time(&cx.now, hour, minute)).map(|z| z.timestamp().as_millisecond());
    let not_the_clock_apps = hidden(state) || state.next.is_some() && state.next_app != AlarmApp::Clock;
    let foreign = state.ringing && time.is_none() && not_the_clock_apps;
    let known = known(cx, state, time);
    Ok(Meant { due: known.or_else(next_of_that_time), told: known.is_some(), ringing: state.ringing, foreign })
}

/// Whose the phone's next alarm is, when it is not surely the clock app's, or that a timer of Iris hides it.
fn owner(state: &AlarmState) -> Value {
    let is = |app| (state.next.is_some() && state.next_app == app).then_some(true);
    json!({"other_app": is(AlarmApp::Other), "app_unknown": is(AlarmApp::Unknown), "hidden_by_timer": hidden(state).then_some(true)})
}

fn named(time: Time) -> Value {
    json!({"time": time.map(|(hour, minute)| data::clock(hour, minute))})
}

/// The next alarm and whose it is, or that the phone names none, for a result in which nothing was turned off.
fn left(cx: &Cx, state: &AlarmState) -> Value {
    let reported = state.next.is_none().then_some(false);
    data::with(json!({"dismissed": false, "next": state.next.and_then(|ms| data::local(cx, ms)), "reported": reported}), owner(state))
}

fn refuse(text: String, facts: Value) -> Reply {
    Reply::failed(text).with_error("not_found", data::known(facts))
}

/// The answer when there is nothing to ask about.
fn nothing(cx: &Cx, state: &AlarmState, time: Time, why: Nothing) -> Reply {
    let text = match (why, state.next) {
        (Nothing::OfTheClockApp, Some(next)) => {
            let key = match state.next_app {
                // the user named its time already: to ask for the time of another one would lead back here
                AlarmApp::Other if time.is_some() => "dismiss_other_app_at",
                AlarmApp::Other => "dismiss_other_app",
                _ => "dismiss_app_unknown",
            };
            cx.msg(key, &[("when", &when(cx, next))])
        }
        (Nothing::Hidden, _) => cx.msg("dismiss_hidden", &[]),
        _ => cx.msg("dismiss_none", &[]),
    };
    refuse(text, data::with(named(time), left(cx, state)))
}

/// When an alarm rings, with the day unless it is today.
fn when(cx: &Cx, ms: i64) -> String {
    let Ok(at) = jiff::Timestamp::from_millisecond(ms) else { return String::new() };
    let local = at.to_zoned(cx.now.time_zone().clone());
    if local.date() == cx.now.date() {
        return at_time(cx, local.hour() as u8, local.minute() as u8);
    }
    describe(at, &cx.now, cx.lang, false)
}

fn at_time(cx: &Cx, hour: u8, minute: u8) -> String {
    cx.msg("at_time", &[("time", &clock(cx, hour, minute))])
}

/// What the user is asked about before a model's call is carried out. The question has the moment only when the phone
/// told it: whether the alarm of a named time rings today, it does not.
pub(super) fn resolve(cx: &mut Cx, time: Time) -> Result<Target, Box<Reply>> {
    let state = cx.host.alarm_state();
    let meant = meant(cx, &state, time).map_err(|why| Box::new(nothing(cx, &state, time, why)))?;
    let at = known(cx, &state, time).and_then(|ms| data::local(cx, ms));
    let facts = if !state.ringing {
        json!({"at": at})
    } else if time.is_some() {
        json!({"ringing": true, "next": at})
    } else {
        data::with(json!({"ringing": true, "next": at}), owner(&state))
    };
    Ok(Target::new(meant.keys(), json!({}), data::known(facts)))
}

/// Asks before an alarm is dismissed: the question of the alarm skill applies to every way of asking, unless the user
/// already confirmed it before the assistant called the tool.
pub(super) fn ask_dismiss(cx: &mut Cx, time: Time) -> Reply {
    let state = cx.host.alarm_state();
    let meant = match meant(cx, &state, time) {
        Ok(meant) => meant,
        Err(why) => return nothing(cx, &state, time, why),
    };
    if cx.confirmed() {
        return dismiss(cx, time);
    }
    cx.ask("dismiss.confirm", json!({"hour": time.map(|t| t.0), "minute": time.map(|t| t.1), "meant": meant.keys()}));
    let known = known(cx, &state, time).map(|ms| when(cx, ms));
    let which = known.clone().or(time.filter(|_| !state.ringing).map(|(hour, minute)| at_time(cx, hour, minute)));
    let mut text = match (time, which) {
        (Some((hour, minute)), _) if state.ringing => cx.msg("dismiss_ask_at", &[("when", &at_time(cx, hour, minute))]),
        (Some(_), Some(which)) => cx.msg("dismiss_ask_at", &[("when", &which)]),
        (None, Some(which)) if !state.ringing => cx.msg("dismiss_ask", &[("when", &which)]),
        _ => cx.msg("dismiss_ask_ringing", &[]),
    };
    // the sound does not say what rings, and there is no request for the ringing one alone
    let otherwise = match (known, time) {
        _ if !state.ringing => None,
        (Some(known), _) => Some(cx.msg("dismiss_or_next", &[("when", &known)])),
        (None, Some(_)) => Some(cx.msg("dismiss_or_that_time", &[])),
        (None, None) => meant.foreign.then(|| cx.msg("dismiss_or_unknown", &[])),
    };
    if let Some(otherwise) = otherwise {
        text = format!("{text} {otherwise}");
    }
    Reply::question(text).with_error("needs_confirmation", data::known(named(time)))
}

/// Dismisses the alarm the user said yes to, when everything is as it was `asked`. It may have rung since: then it still
/// rings or is already turned off by hand, which the core cannot tell for sure. What rang may have stopped, or the next
/// alarm be another one. Then nothing is dismissed, and the model learns why.
pub(super) fn dismiss_confirmed(cx: &mut Cx, time: Time, asked: Meant) -> Reply {
    let state = cx.host.alarm_state();
    let has_come = asked.due.is_some_and(|at| at <= cx.now.timestamp().as_millisecond());
    if !has_come && meant(cx, &state, time).is_ok_and(|now| now.is_still(&asked)) {
        return dismiss(cx, time);
    }
    let stopped = asked.ringing && !state.ringing;
    let at = asked.due.and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok()).map(|at| at.to_zoned(cx.now.time_zone().clone()));
    let text = match at.filter(|_| has_come) {
        _ if stopped => cx.msg("dismiss_stopped", &[]),
        Some(at) => cx.msg("dismiss_too_late", &[("time", &clock(cx, at.hour() as u8, at.minute() as u8))]),
        None if state.ringing && !asked.ringing => cx.msg("dismiss_rings_now", &[]),
        None => cx.msg("dismiss_other_next", &[]),
    };
    // a moment that only follows from the named time is no alarm the phone told of
    let at = asked.due.filter(|_| !asked.ringing && asked.told);
    let why = json!({
        "at": at.and_then(|ms| data::local(cx, ms)),
        "ringing_stopped": stopped.then_some(true),
        "may_be_ringing": (!stopped && (has_come || state.ringing)).then_some(true),
    });
    refuse(text, data::with(data::with(named(time), why), left(cx, &state)))
}

fn dismiss(cx: &mut Cx, time: Time) -> Reply {
    // the clock app does not say whether it did it, so neither does the result
    let data = data::with(json!({"confirmed": false}), named(time));
    match cx.host.device(&DeviceAction::DismissAlarm { hour: time.map(|t| t.0), minute: time.map(|t| t.1) }) {
        Ok(_) => {
            cx.lasting("alarm.dismiss", named(time));
            Reply::done(cx.msg(if time.is_some() { "dismissed_at" } else { "dismissed" }, &[])).with_data(data)
        }
        Err(error) => no_clock(cx, &error),
    }
}
