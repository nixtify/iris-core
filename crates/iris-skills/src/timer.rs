//! Timers: set, ask how long is left, cancel. Several can run at once, each with a name. One can have several steps that
//! run one after the other ([`sequence`]).

mod names;
mod sequence;
mod spoken;

use crate::denied::{self, Does};
use crate::{choice, data};
use iris_core::time::{describe, describe_duration, resolve, scan, scan_duration, HalfDay};
use iris_core::actions::Args;
use iris_core::{ring, Card, Cx, Entry, EntryKind, HostError, Reply, Ring, Skill};
use names::{label, labelled, name_in, named};
use serde_json::{json, Value};
use spoken::Spoken;

pub struct Timer;

impl Skill for Timer {
    fn manifest(&self) -> &'static str {
        include_str!("../data/timer/skill.toml")
    }

    fn language(&self, code: &str) -> Option<&'static str> {
        match code {
            "de" => Some(include_str!("../data/timer/de.toml")),
            "en" => Some(include_str!("../data/timer/en.toml")),
            _ => None,
        }
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        let label = args.text("label").map(str::to_string);
        let secs = args.int("seconds");
        Some(match action {
            "timer.set" => start(cx, secs?, label.map(|l| iris_core::text::capitalise(&l)).unwrap_or_default(), None),
            "timer.show" => {
                let timers = running(cx);
                let shown = label.as_deref().map_or_else(|| timers.clone(), |l| labelled(&timers, l));
                // timers run, but none of that name: the model learns which ones do
                let missed = shown.is_empty() && !timers.is_empty();
                let reply = show(cx, shown);
                if missed { reply.with_error("not_found", choices(cx, "timers", &timers)) } else { reply }
            }
            "timer.sequence" => sequence::start(cx, args),
            "timer.cancel" => match chosen(cx, running(cx), args, args.flag("all").unwrap_or(false)) {
                Ok(targets) => remove(cx, targets),
                Err(reply) => *reply,
            },
            "timer.pause" | "timer.resume" | "timer.extend" | "timer.skip" => {
                // only a sequence has a next step
                let among = if action == "timer.skip" { sequence::all_running(cx) } else { running(cx) };
                match chosen(cx, among, args, false) {
                    Ok(mut one) => apply(cx, one.remove(0), &action["timer.".len()..], secs),
                    Err(reply) => *reply,
                }
            }
            _ => return None,
        })
    }

    fn handle(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        // "die Abfolge" can be something else as long as none runs
        if intent != "sequence" && intent != "set" && sequence::is_meant(cx) && sequence::all_running(cx).is_empty() {
            return None;
        }
        match intent {
            "set" | "pause" | "resume" | "extend" | "restart" if asks(cx, "leave") => self.handle("keep", cx),
            "set" if asks(cx, "none") => Some(Reply::done(cx.msg("left_out", &[]))),
            // "nicht auf 5 sondern auf 10 Minuten": which one is meant is not guessed
            "set" if asks(cx, "other") => {
                cx.ask("set.duration", json!({ "name": "" }));
                Some(Reply::question(cx.msg("ask_duration", &[])))
            }
            // several lengths start nothing here, and what is said to them knows "not" as well
            "set" if !sequence::asked_for(cx, &cx.utt.norms()) => not_clear(cx, Does::Start).or_else(|| set(cx, None)),
            "set" => set(cx, None),
            denied::UNSURE => denied::answered(cx),
            // "Nicht 5 Minuten": asked once more
            "set.duration" if denied::time_denied(cx, &vec![false; cx.utt.len()]) => {
                let state = cx.state.clone();
                cx.ask("set.duration", state);
                Some(Reply::question(cx.msg("ask_duration", &[])))
            }
            "set.duration" => {
                let name = cx.state["name"].as_str().unwrap_or_default().to_string();
                set(cx, Some(name))
            }
            "set.name" => {
                let secs = cx.state["secs"].as_i64().unwrap_or(0);
                let said = cx.utt.norm.clone();
                let name = if cx.list("no_name").contains(&said) { String::new() } else { name_in(cx, &vec![false; cx.utt.len()]) };
                Some(start(cx, secs, name, None))
            }
            "query" => Some(query(cx)),
            // "Wie lange noch die Nudeln?": a question about a timer only when one has that name
            "query.named" => {
                let timers = named(cx, &running(cx));
                (!timers.is_empty()).then(|| show(cx, timers))
            }
            "sequence" => Some(sequence::not_offline(cx, "needs_model")),
            "skip" => (!sequence::all_running(cx).is_empty()).then(|| not_clear(cx, Does::End).unwrap_or_else(|| control(cx, intent, false))),
            // a bare "weiter" is for a sequence that stands still
            "go_on" => sequence::all_running(cx).iter().any(stands).then(|| not_clear(cx, Does::End).unwrap_or_else(|| control(cx, intent, false))),
            "keep" => Some(Reply::done(cx.msg(if running(cx).is_empty() { "none" } else { "kept" }, &[]))),
            "cancel" | "cancel.which" | "pause" | "resume" | "restart" if later(cx) => Some(Reply::failed(cx.lang.messages.get("not_later", &[]))),
            // "Stopp den Timer Hose kürzen" and a timer that is called "Ändern"
            "change" | "extend" if says(cx, "stops") && scan_duration(&cx.utt.norms(), cx.lang).is_none() => self.handle("cancel", cx),
            "pause" | "resume" | "extend" | "restart" => Some(not_clear(cx, Does::End).unwrap_or_else(|| control(cx, intent, false))),
            "control.which" => {
                let action = cx.state["action"].as_str().unwrap_or("pause").to_string();
                Some(not_clear(cx, Does::End).unwrap_or_else(|| control(cx, &action, true)))
            }
            "one.confirm" => spoken::answered(cx),
            // the network takes "Verkürz ihn" for the end of the timer: without a word that ends it, it does not
            "cancel" if says(cx, "alters") && !says(cx, "ends") => self.handle(if says(cx, "rewrites") { "change" } else { "extend" }, cx),
            "change" => Some(Reply::failed(cx.msg("no_change", &[]))),
            "cancel" | "cancel.which" => Some(not_clear(cx, Does::End).unwrap_or_else(|| cancel(cx, intent == "cancel.which"))),
            _ => None,
        }
    }
}

/// Whether the sentence has what the language's expression of that name describes, outside the names of the timers:
/// "Verlängere den Timer Hose kürzen" shortens nothing.
fn says(cx: &Cx, what: &str) -> bool {
    let mut names = vec![false; cx.utt.len()];
    cx.store.all(Some(EntryKind::Timer)).iter().filter_map(|timer| label(cx, timer)).for_each(|name| denied::mark_phrase(cx.utt, &name, &mut names));
    let words: Vec<&str> = cx.utt.norms().into_iter().zip(names).filter_map(|(word, named)| (!named).then_some(word)).collect();
    cx.expr(what).is_some_and(|re| re.is_match(&words.join(" ")))
}

/// "auf 3 Minuten", "to 3 minutes": a new length, and not how much to add or take away.
fn new_length(cx: &Cx) -> bool {
    let words = cx.utt.norms();
    let Some(first) = scan_duration(&words, cx.lang).and_then(|(_, used)| used.iter().position(|used| *used)) else { return false };
    // "auf noch 3 Minuten", "auf die 3 Minuten"
    let filler = |word: &str| cx.list("before_length").iter().any(|w| w == word);
    let lead = words[..first].iter().rev().find(|word| !filler(word));
    lead.is_some_and(|word| cx.list("new_length").iter().any(|w| w == word))
}

/// Whether the sentence without its duration is `what`, as the language's expression of that name describes it.
fn asks(cx: &Cx, what: &str) -> bool {
    let words = cx.utt.norms();
    let used = scan_duration(&words, cx.lang).map_or_else(|| vec![false; words.len()], |(_, used)| used);
    denied::is_about(cx, what, &words, &used)
}

/// The question what a "not" in the sentence means.
fn not_clear(cx: &mut Cx, does: Does) -> Option<Reply> {
    let words = cx.utt.norms();
    let used = scan_duration(&words, cx.lang).map_or_else(|| scan(&words, cx.lang).used, |(_, used)| used);
    denied::doubt(cx, does, &used)
}

/// The timers that run, are paused or wait. A sequence is taken as it stands now, also when its alert is late.
fn running(cx: &Cx) -> Vec<Entry> {
    let mut timers: Vec<Entry> = cx.store.all(Some(EntryKind::Timer)).into_iter().filter(|e| e.pending).collect();
    timers.iter_mut().for_each(|t| {
        t.catch_up(cx.now_ms());
    });
    timers
}

/// Those of them a sentence can mean: only sequences when it says so.
fn meant(cx: &Cx) -> Vec<Entry> {
    if sequence::is_meant(cx) { sequence::all_running(cx) } else { running(cx) }
}

fn stands(timer: &Entry) -> bool {
    timer.remaining_ms > 0 || timer.waits()
}

/// `answering` carries the name from the first turn when this is the reply to "how long?".
/// "Stopp alle Timer in 5 Minuten": not now. A day or a time in a timer's own name is none.
fn later(cx: &Cx) -> bool {
    let mut names = vec![false; cx.utt.len()];
    cx.store.all(Some(EntryKind::Timer)).iter().for_each(|timer| denied::mark_phrase(cx.utt, &timer.title, &mut names));
    // "pause the timer for a moment" names no time
    cx.list("asides").iter().for_each(|aside| denied::mark_phrase(cx.utt, aside, &mut names));
    denied::later(cx, &names)
}

/// Seconds to add, or to take away: "Verkürz den Nudeltimer um 5 Minuten".
fn change_by(cx: &Cx) -> Option<i64> {
    let (secs, _) = scan_duration(&cx.utt.norms(), cx.lang)?;
    Some(if says(cx, "less") { -secs } else { secs })
}

fn set(cx: &mut Cx, answering: Option<String>) -> Option<Reply> {
    let norms = cx.utt.norms();
    if sequence::asked_for(cx, &norms) {
        return Some(sequence::not_offline(cx, "several"));
    }
    let mut found = scan_duration(&norms, cx.lang);
    let mut until = None;
    if found.is_none() {
        // "für 16:30 Uhr morgen": a clock time makes a timer that runs until then
        let times = scan(&norms, cx.lang);
        if times.expr.clock.is_some() || times.expr.day.is_some() {
            if let Ok(at) = resolve(&times.expr, &cx.now, HalfDay::Nearest) {
                let secs = (at.at.as_second() - cx.now.timestamp().as_second()).max(1);
                found = Some((secs, times.used));
                until = Some(at.at);
            }
        }
    }
    if found.is_none() && answering.is_some() && norms.len() == 1 {
        // "ten" as an answer means minutes
        found = cx.lang.number(norms[0]).map(|n| (n * 60, vec![true]));
    }
    let used = found.as_ref().map(|f| f.1.clone()).unwrap_or_else(|| vec![false; norms.len()]);
    let name = answering.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| name_in(cx, &used));
    let Some((secs, _)) = found else {
        cx.ask("set.duration", json!({ "name": name }));
        return Some(Reply::question(cx.msg("ask_duration", &[])));
    };
    if !(1..=604_800).contains(&secs) {
        return Some(Reply::failed(cx.msg("too_long", &[])));
    }
    // asked for step by step ("Erstelle einen Timer" … "zehn Minuten"): the name is asked too
    if answering.as_ref().is_some_and(|n| n.is_empty()) && until.is_none() {
        cx.ask("set.name", json!({ "secs": secs }));
        return Some(Reply::question(cx.msg("ask_name", &[])));
    }
    Some(start(cx, secs, name, until))
}

/// Starts the timer and says so, or says why the phone will not ring for it. Such a timer is not kept: it would run
/// out unnoticed.
fn start(cx: &mut Cx, secs: i64, name: String, until: Option<jiff::Timestamp>) -> Reply {
    let now = cx.now_ms();
    let title = if name.is_empty() { cx.msg("default_name", &[]) } else { name.clone() };
    let mut entry = Entry::new(cx.new_id(), EntryKind::Timer, title, now, &cx.host.zone());
    entry.due_at = Some(now + secs * 1000);
    entry.duration_ms = secs * 1000;
    cx.store.put(entry.clone());
    let ring = ring::plan(cx.host, &entry);
    let duration = match until {
        Some(at) => describe(at, &cx.now, cx.lang, false),
        None => describe_duration(secs, cx.lang),
    };
    if let Ring::Silent(error) = &ring {
        let denied = *error == HostError::Denied;
        let key = match (denied, until.is_some()) {
            (true, false) => "not_set_denied",
            (true, true) => "not_set_until_denied",
            (false, false) => "not_set",
            (false, true) => "not_set_until",
        };
        return take_back(cx, &entry.id, error, cx.msg(key, &[("duration", &duration)]));
    }
    let key = match (until.is_some(), name.is_empty()) {
        (false, true) => "set",
        (false, false) => "set_named",
        (true, true) => "set_until",
        (true, false) => "set_until_named",
    };
    let text = ring.told(cx.msg(key, &[("name", &name), ("duration", &duration)]), |key| cx.msg(key, &[]));
    let data = data::known(json!({"label": label(cx, &entry), "seconds": secs, "ends_at": entry.due_at.and_then(|at| data::local(cx, at))}));
    let data = data::with(data, ring.facts());
    Reply::done(text).with_data(data).with_card(Card::Timer { entry })
}

/// The phone will not ring for a new timer: nothing of it stays, and `said` tells the user.
fn take_back(cx: &Cx, id: &str, error: &HostError, said: String) -> Reply {
    // the host may have planned part of it
    cx.host.unschedule(id);
    cx.store.delete(id);
    let data = data::known(json!({"permission": (*error == HostError::Denied).then_some(ring::PERMISSION)}));
    Reply::failed(said).with_error(data::host_error(error), data)
}

/// A timer as a language model sees it: its name if it has one, what is left, and when it rings or that it is paused.
fn fact(cx: &Cx, timer: &Entry) -> Value {
    if let Some(sequence) = &timer.sequence {
        return sequence::fact(cx, timer, sequence);
    }
    let paused = timer.remaining_ms > 0;
    let ends_at = timer.due_at.filter(|_| !paused).and_then(|at| data::local(cx, at));
    data::known(json!({"label": label(cx, timer), "left_seconds": data::left_seconds(cx, timer), "ends_at": ends_at, "paused": paused.then_some(true)}))
}

fn facts(cx: &Cx, key: &str, timers: &[Entry]) -> Value {
    json!({ key: timers.iter().map(|t| fact(cx, t)).collect::<Vec<_>>() })
}

/// Timers the model can choose from: as in `facts`, each with the `id` that names it.
fn choices(cx: &Cx, key: &str, timers: &[Entry]) -> Value {
    let running = running(cx);
    let choice = |t: &Entry| data::with(json!({"id": choice::id(&t.id, running.iter().map(|r| r.id.as_str()))}), fact(cx, t));
    json!({ key: timers.iter().map(choice).collect::<Vec<_>>() })
}

fn query(cx: &mut Cx) -> Reply {
    let timers = meant(cx);
    if timers.is_empty() {
        return Reply::done(cx.msg("none", &[]));
    }
    // "Wie lange läuft der Nudeltimer noch?": only that one
    let named = named(cx, &timers);
    show(cx, if named.is_empty() { timers } else { named })
}

/// What is left of the running timers `timers`, said and as a card.
fn show(cx: &mut Cx, timers: Vec<Entry>) -> Reply {
    let data = facts(cx, "timers", &timers);
    if timers.is_empty() {
        return Reply::done(cx.msg("none", &[])).with_data(data);
    }
    let lines: Vec<String> = timers
        .iter()
        .map(|t| {
            if let Some(sequence) = &t.sequence {
                return sequence::left(cx, t, sequence);
            }
            let left = describe_duration(data::left_seconds(cx, t), cx.lang);
            match label(cx, t) {
                Some(name) if timers.len() > 1 || !name.is_empty() => cx.msg("left_named", &[("name", &name), ("left", &left)]),
                _ => cx.msg("left", &[("left", &left)]),
            }
        })
        .collect();
    Reply::done(lines.join(" ")).with_data(data).with_card(Card::Entries { title: cx.msg("default_name", &[]), items: timers })
}

fn cancel(cx: &mut Cx, answering: bool) -> Reply {
    let timers = meant(cx);
    if timers.is_empty() {
        return Reply::done(cx.msg("none", &[]));
    }
    if let Some(reply) = denied::exception(cx, &[]) {
        return reply;
    }
    let all = spoken::all(cx);
    match spoken::find(cx, &timers, answering) {
        Spoken::Certain(targets) => remove(cx, targets),
        Spoken::Perhaps(one) if !all => spoken::ask(cx, &one, "cancel", None),
        _ if all => remove(cx, timers),
        _ if answering => Reply::failed(cx.msg("not_found", &[])),
        _ => {
            let names = timers.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(", ");
            cx.ask("cancel.which", json!({}));
            Reply::question(cx.msg("which", &[("names", &names)]))
        }
    }
}

/// Cancels `targets` and says so.
fn remove(cx: &mut Cx, targets: Vec<Entry>) -> Reply {
    let data = facts(cx, "cancelled", &targets);
    for t in &targets {
        cx.host.unschedule(&t.id);
        cx.store.delete(&t.id);
    }
    let text = match targets.as_slice() {
        [one] if one.sequence.is_some() => cx.msg("cancelled_sequence", &[("name", &one.title)]),
        [one] => match label(cx, one) {
            Some(name) => cx.msg("cancelled_named", &[("name", &name)]),
            None => cx.msg("cancelled", &[]),
        },
        many => cx.messages.plural("cancelled_all", many.len() as i64, &[]),
    };
    Reply::done(text).with_data(data)
}

/// Several timers fit what the action names: nothing happens, and the model learns between which to ask.
fn unclear(cx: &Cx, timers: &[Entry]) -> Reply {
    Reply::failed(cx.lang.messages.get("action_unclear", &[])).with_error("ambiguous", choices(cx, "choices", timers))
}

/// Which of `timers` an action means: the one with the `id`, whatever name stands beside it; otherwise those named
/// `label`, or all when there is no name. Several are meant only with `all`. Without it they are unclear: nothing
/// happens, and the model learns between which to ask.
fn chosen(cx: &Cx, timers: Vec<Entry>, args: &Args, all: bool) -> Result<Vec<Entry>, Box<Reply>> {
    if timers.is_empty() {
        return Err(Box::new(Reply::done(cx.msg("none", &[])).with_error("not_found", choices(cx, "timers", &[]))));
    }
    let (fitting, all): (Vec<Entry>, bool) = match (args.text("id"), args.text("label")) {
        (Some(id), _) => (choice::named(&timers, |t| &t.id, id).into_iter().cloned().collect(), false),
        (None, Some(label)) => (labelled(&timers, label), all),
        (None, None) => (timers.clone(), all),
    };
    match fitting.len() {
        0 => Err(Box::new(Reply::failed(cx.msg("not_found", &[])).with_error("not_found", choices(cx, "timers", &timers)))),
        1 => Ok(fitting),
        _ if all => Ok(fitting),
        _ => Err(Box::new(unclear(cx, &fitting))),
    }
}

/// Pause, resume, extend or restart the timer the sentence names, or the only one; asks which when there are several.
/// `skip` is for sequences, `go_on` for those that stand still.
fn control(cx: &mut Cx, action: &str, answering: bool) -> Reply {
    let timers = match action {
        "skip" => sequence::all_running(cx),
        "go_on" => sequence::all_running(cx).into_iter().filter(stands).collect(),
        _ => meant(cx),
    };
    if timers.is_empty() {
        return Reply::done(cx.msg("none", &[]));
    }
    if let Some(reply) = denied::exception(cx, &[]) {
        return reply;
    }
    if action == "extend" && new_length(cx) {
        return Reply::failed(cx.msg("no_change", &[]));
    }
    // said with the request, or with the answer to "which one?"
    let extra = if action == "extend" { change_by(cx).or(cx.state["seconds"].as_i64()) } else { None };
    let target = match spoken::find(cx, &timers, answering) {
        Spoken::Certain(mut one) if one.len() == 1 => one.remove(0),
        Spoken::Perhaps(one) => return spoken::ask(cx, &one, action, extra),
        _ if answering => return Reply::failed(cx.msg("not_found", &[])),
        _ => {
            let names = timers.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(", ");
            cx.ask("control.which", json!({ "action": action, "seconds": extra }));
            return Reply::question(cx.msg("which_control", &[("names", &names)]));
        }
    };
    apply(cx, target, action, extra)
}

/// Pauses, resumes, extends (by `extra` seconds), restarts `target` or skips to its next step, and says so.
fn apply(cx: &mut Cx, target: Entry, action: &str, extra: Option<i64>) -> Reply {
    let now = cx.now_ms();
    let mut entry = target;
    let key = match action {
        "pause" if entry.waits() => "waiting",
        "pause" if entry.pause(now) => "paused",
        "pause" => "already_paused",
        "resume" | "go_on" if entry.resume(now) => "resumed",
        "resume" | "go_on" => "not_paused",
        "skip" if entry.skip(now) => "skipped",
        "skip" => return sequence::finish(cx, &entry),
        "extend" => {
            let Some(secs) = extra else {
                let key = if says(cx, "less") { "ask_less" } else { "ask_more" };
                return Reply::failed(cx.msg(key, &[])).with_error("missing_field", json!({"field": "seconds"}));
            };
            // nothing left would ring at once
            if secs < 0 && data::left_seconds(cx, &entry) + secs <= 0 {
                let left = describe_duration(data::left_seconds(cx, &entry), cx.lang);
                return Reply::failed(cx.msg("too_short", &[("left", &left)]));
            }
            entry.extend(secs * 1000, now);
            if secs < 0 { "shortened" } else { "extended" }
        }
        _ => {
            entry.restart(now);
            "restarted"
        }
    };
    // the host plans a running timer's alarm and shows a paused one as paused (remaining_ms > 0)
    let changed = !matches!(key, "already_paused" | "not_paused" | "waiting");
    let ring = if changed {
        cx.store.put(entry.clone());
        cx.host.unschedule(&entry.id);
        ring::plan(cx.host, &entry)
    } else {
        Ring::OnTime
    };
    let more = extra.map(|s| describe_duration(s.abs(), cx.lang)).unwrap_or_default();
    let left = describe_duration(data::left_seconds(cx, &entry), cx.lang);
    // a timer that already was as asked: the model must not claim to have changed it
    let data = data::with(fact(cx, &entry), json!({"added_seconds": extra, "changed": (!changed).then_some(false)}));
    let data = data::with(data, ring.facts());
    let whole = entry.sequence.as_ref().map_or(entry.duration_ms, |s| s.length_ms());
    let duration = describe_duration(whole / 1000, cx.lang);
    let name = sequence::place(cx, &entry);
    let text = ring.told(cx.msg(key, &[("name", &name), ("left", &left), ("more", &more), ("duration", &duration)]), |key| cx.msg(key, &[]));
    Reply::done(text).with_data(data).with_card(Card::Timer { entry })
}
