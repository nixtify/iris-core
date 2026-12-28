//! Alarms, through the device's clock app: set one, ask for the next, open the list.
//!
//! A bare hour is taken as said ("um fünf" is 5:00): the user who asks a clock for an alarm at
//! five means the next five on a 24-hour dial, and the reply names the time in full.

mod dismiss;
mod moved;

use crate::data;
use crate::denied::{about, answered, doubt, exception, nothing_repeats, ruled_out, time_denied, unclear, Does, UNSURE};
use dismiss::{ask_dismiss, dismiss_confirmed, Meant};
use moved::Moved;
use iris_core::actions::Args;
use iris_core::time::{describe, resolve, scan, scan_whole, HalfDay, Repeat, TimeError, TimeExpr, Unclear};
use iris_core::{AlarmRequest, AlarmState, Cx, HostError, Reply, Skill, Target};
use jiff::ToSpan;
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
                    None => next_time(&cx.now, hour, minute)?.timestamp(),
                };
                // certain weekdays win over a plain repetition
                let repeat = Repeat::on(&args.weekdays("days")).or(match args.text("repeat") {
                    Some("daily") => Some(Repeat::Daily),
                    Some("weekdays") => Some(Repeat::Weekdays),
                    Some("weekly") => Some(Repeat::Weekly),
                    _ => None,
                });
                request(cx, at, (hour, minute), repeat)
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
        if let Some(reply) = nothing_repeats(cx).filter(|_| intent == "set") {
            return Some(reply);
        }
        match intent {
            // "Mach den Wecker um 7 aus" has all that setting one has, and "nicht aus" all that turning it off has
            "set" | "off" | "dismiss" | "delete" if about(cx, "leave").is_some() => Some(Reply::done(cx.msg("left_alone", &[]))),
            "set" => Some(turn_off(cx).or_else(|| not_clear(cx, Does::Start)).unwrap_or_else(|| if wakes(cx) { set(cx) } else { ask_first(cx) })),
            "set.confirm" if cx.lang.dialog.is_no(&cx.utt.norm) => Some(Reply::done(cx.msg("left_alone", &[]))),
            "set.confirm" if cx.lang.dialog.is_yes(&cx.utt.norm) => Some(set(cx)),
            // "Nicht um 7": asked once more
            "set.time" if time_denied(cx, &scan(&cx.utt.norms(), cx.lang).used) => {
                cx.ask("set.time", json!({}));
                Some(Reply::question(cx.msg("time_unclear", &[])))
            }
            "set.time" => Some(set(cx)),
            "off" => turn_off(cx),
            "next" => Some(next(cx)),
            UNSURE => answered(cx),
            "dismiss" | "delete" if exception(cx, &[]).is_some() => exception(cx, &[]),
            "dismiss" | "delete" => {
                if let Some(question) = not_clear(cx, Does::End) {
                    return Some(question);
                }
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

/// The network hears an alarm in most sentences with a time, "Ich muss um 5 zum Arzt": asked first. Left unanswered it would
/// not help, as the phone then runs the network itself and sets the alarm.
fn ask_first(cx: &mut Cx) -> Reply {
    let found = scan_whole(&cx.utt.norms(), cx.lang);
    // what the sentence leaves open is asked about by `set`
    let Some(resolved) = resolve(&found.expr, &cx.now, HalfDay::AsSaid).ok().filter(|_| found.unclear.is_none()) else { return set(cx) };
    // a question would drop the other request in the sentence
    if cx.more_follows() {
        return Reply::done(cx.msg("left_alone", &[]));
    }
    cx.ask("set.confirm", json!({"asked": found.expr}));
    Reply::question(cx.msg("ask_first", &[("when", &describe(resolved.at, &cx.now, cx.lang, false))]))
}

/// Whether the sentence asks for an alarm, or names no time at all.
fn wakes(cx: &Cx) -> bool {
    let says = |name: &str, text: &str| cx.expr(name).is_none_or(|re| re.is_match(text));
    let norms = cx.utt.norms();
    let used = scan(&norms, cx.lang).used;
    let beside: Vec<&str> = norms.iter().zip(used).filter_map(|(word, used)| (!used).then_some(*word)).collect();
    says("wakes", &cx.utt.norm) || beside.len() == norms.len() || says("beside_time", &beside.join(" "))
}

/// The next moment the clock shows `hour:minute`: today when it is still ahead, otherwise tomorrow.
fn next_time(now: &jiff::Zoned, hour: u8, minute: u8) -> Option<jiff::Zoned> {
    let today = now.date().at(hour as i8, minute as i8, 0, 0).to_zoned(now.time_zone().clone()).ok()?;
    if today.timestamp() > now.timestamp() {
        return Some(today);
    }
    now.date().tomorrow().ok()?.at(hour as i8, minute as i8, 0, 0).to_zoned(now.time_zone().clone()).ok()
}

/// The time of an alarm the assistant was told, as hour and minute.
fn named_time(args: &Args) -> Option<(u8, u8)> {
    let (hour, minute) = args.text("time")?.split_once(':')?;
    Some((hour.parse().ok()?, minute.parse().ok()?))
}

/// A timer or reminder of Iris is the phone's next alarm, and the phone tells of none after it.
fn hidden(state: &AlarmState) -> bool {
    state.hidden && state.next.is_none()
}

/// The next alarm as a language model sees it: without `next` when the phone reports none, or cannot show it.
fn upcoming(cx: &Cx, state: &AlarmState) -> Value {
    let unseen = hidden(state);
    data::known(json!({"next": state.next.and_then(|ms| data::local(cx, ms)), "reported": unseen.then_some(false), "hidden_by_timer": unseen.then_some(true)}))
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
    let state = cx.host.alarm_state();
    match state.next.and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok()) {
        Some(at) => Reply::done(cx.msg("next", &[("when", &describe(at, &cx.now, cx.lang, false))])),
        None => Reply::done(cx.msg(if hidden(&state) { "hidden" } else { "none" }, &[])),
    }
    .with_data(upcoming(cx, &state))
}

fn show(cx: &mut Cx) -> Reply {
    match cx.host.show_alarms() {
        // the clock app shows its list; Android tells Iris only the next alarm
        Ok(()) => Reply::done(cx.msg("list_opened", &[])).with_data(data::with(json!({"opened": "clock_app"}), upcoming(cx, &cx.host.alarm_state()))),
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

/// The question what a "not" in the sentence means, unless it only rules out one time of two: then the time is asked for.
fn not_clear(cx: &mut Cx, does: Does) -> Option<Reply> {
    if ruled_out(cx).is_some() {
        return None;
    }
    let used = scan(&cx.utt.norms(), cx.lang).used;
    doubt(cx, does, &used)
}

fn set(cx: &mut Cx) -> Reply {
    let norms = cx.utt.norms();
    // with the time ruled out there is none left to set, and it asks
    let found = scan_whole(&norms, cx.lang);
    let moved = Moved::heard(cx, &found);
    // the answer to "An welchem Datum?" goes with the time that was said before it
    let before: Option<TimeExpr> = serde_json::from_value(cx.state["without_day"].clone()).ok();
    let waits_for_day = before.is_some();
    let day_unknown = match found.unclear {
        Some(Unclear::Day) if found.times.is_empty() => true,
        Some(Unclear::Day) => return unclear(cx, Unclear::Times),
        Some(why) => return unclear(cx, why),
        None => false,
    };
    // "um 7 um eine Stunde": earlier or later, and from when, only the user knows
    let mut expr: TimeExpr = if ruled_out(cx).is_some() || found.moved_by { TimeExpr::default() } else { found.expr };
    expr.merge(before.unwrap_or_default());
    // the time of the sentence Iris asked about first
    expr.merge(serde_json::from_value(cx.state["asked"].clone()).unwrap_or_default());
    if day_unknown || (waits_for_day && !expr.has_day()) {
        // a question would drop the other request in the sentence
        if cx.more_follows() {
            return unclear(cx, Unclear::Day);
        }
        cx.ask("set.time", json!({"without_day": expr.without_day(), "moved": moved}));
        return Reply::question(cx.msg("ask_day", &[]));
    }
    let resolved = match resolve(&expr, &cx.now, HalfDay::AsSaid) {
        Ok(r) => r,
        Err(error) => {
            let key = if matches!(error, TimeError::Missing) { "ask_time" } else { "time_unclear" };
            cx.ask("set.time", json!({"moved": moved}));
            return Reply::question(cx.msg(key, &[]));
        }
    };
    let z = resolved.at.to_zoned(cx.now.time_zone().clone());
    let reply = request(cx, resolved.at, (z.hour() as u8, z.minute() as u8), resolved.repeat);
    if reply.error == Some(ONLY_NEXT_TIME) && !cx.more_follows() {
        return offer_reminder(cx, resolved.at, &reply.text);
    }
    moved.old_stays(cx, reply, &expr)
}

/// The code of an alarm for another day than the clock app would ring it on.
const ONLY_NEXT_TIME: &str = "only_next_time";

/// Asks whether a reminder should come at the time no alarm can be set for: Iris plans those herself, with their date.
fn offer_reminder(cx: &mut Cx, at: jiff::Timestamp, why: &str) -> Reply {
    let state = json!({"title": cx.msg("reminder_title", &[]), "at_ms": at.as_millisecond()});
    cx.ask_for("reminder", "create.offered.confirm", state);
    let offer = cx.msg("offer_reminder", &[("when", &describe(at, &cx.now, cx.lang, false))]);
    Reply::question(format!("{why} {offer}"))
}

/// Asks the clock app for the alarm that rings at `at`, or from then on at `hour:minute` on the days of `repeat`.
fn request(cx: &mut Cx, at: jiff::Timestamp, (hour, minute): (u8, u8), repeat: Option<Repeat>) -> Reply {
    let weekday = |z: &jiff::Zoned| z.weekday().to_monday_one_offset() as u8;
    let start = at.to_zoned(cx.now.time_zone().clone());
    // "every week" is every week on the day of the date
    let repeat = repeat.and_then(|r| if r == Repeat::Weekly { Repeat::on(&[weekday(&start)]) } else { Some(r) });
    let next = next_time(&cx.now, hour, minute);
    let told = |z: &jiff::Zoned| (describe(z.timestamp(), &cx.now, cx.lang, false), data::local(cx, z.timestamp().as_millisecond()));
    let Some(repeat) = repeat else {
        // it takes no date either and rings the next time the clock shows this time
        if let Some((when, would_ring)) = next.filter(|z| z.date() != start.date()).map(|z| told(&z)) {
            let facts = json!({"at": data::local(cx, at.as_millisecond()), "would_ring": would_ring});
            return Reply::failed(cx.msg("only_next_time", &[("when", &when)])).with_error(ONLY_NEXT_TIME, facts);
        }
        return send(cx, &AlarmRequest { at_ms: at.as_millisecond(), hour, minute, days: Vec::new() }, &describe(at, &cx.now, cx.lang, false));
    };
    // the days the clock app repeats it on (Monday = 1), and the first one from a moment on
    let days = repeat.days();
    let first = |from: &jiff::Zoned| (0..7).filter_map(|n| from.checked_add(n.days()).ok()).find(|z| days.contains(&weekday(z)));
    let first_wanted = first(&start).unwrap_or(start);
    // it takes no start day and rings on the first of the days there is
    if let Some((when, would_ring)) = next.and_then(|z| first(&z)).filter(|z| z.date() < first_wanted.date()).map(|z| told(&z)) {
        return Reply::failed(cx.msg("no_start_day", &[("when", &when)])).with_error("no_start_day", json!({"would_ring": would_ring}));
    }
    let when = cx.msg("repeating_when", &[("repeat", &repeat.spoken(cx.lang)), ("time", &clock(cx, hour, minute))]);
    send(cx, &AlarmRequest { at_ms: first_wanted.timestamp().as_millisecond(), hour, minute, days }, &when)
}

/// Hands the alarm to the clock app and says what is known: set (confirmed), handed over (no receipt) or not possible.
fn send(cx: &mut Cx, request: &AlarmRequest, when: &str) -> Reply {
    match cx.host.set_alarm(request) {
        Ok(confirmed) => {
            cx.lasting("alarm.set", json!({"time": data::clock(request.hour, request.minute)}));
            let text = cx.msg(if confirmed { "set" } else { "handed_over" }, &[("when", when)]);
            Reply::done(text).with_data(data::with(requested(cx, request), json!({"confirmed": confirmed})))
        }
        Err(error) => no_clock(cx, &error),
    }
}
