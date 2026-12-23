//! Timers: set, ask how long is left, cancel. Several can run at once, each with a name.

use crate::{choice, data, denied};
use iris_core::time::{describe, describe_duration, resolve, scan, scan_duration, HalfDay};
use iris_core::actions::Args;
use iris_core::{ring, Card, Cx, Entry, EntryKind, HostError, Reply, Ring, Skill};
use serde_json::{json, Value};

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
                let shown: Vec<Entry> = timers.iter().filter(|t| label.as_deref().is_none_or(|l| same_name(&t.title, l))).cloned().collect();
                // timers run, but none of that name: the model learns which ones do
                let missed = shown.is_empty() && !timers.is_empty();
                let reply = show(cx, shown);
                if missed { reply.with_error("not_found", choices(cx, "timers", &timers)) } else { reply }
            }
            "timer.cancel" => match chosen(cx, args, args.flag("all").unwrap_or(false)) {
                Ok(targets) => remove(cx, targets),
                Err(reply) => *reply,
            },
            "timer.pause" | "timer.resume" | "timer.extend" => match chosen(cx, args, false) {
                Ok(mut one) => apply(cx, one.remove(0), &action["timer.".len()..], secs),
                Err(reply) => *reply,
            },
            _ => return None,
        })
    }

    fn handle(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        match intent {
            "set" | "pause" | "resume" | "extend" | "restart" if asks(cx, "leave") => self.handle("keep", cx),
            "set" if asks(cx, "none") => Some(Reply::done(cx.msg("left_out", &[]))),
            // "nicht auf 5 sondern auf 10 Minuten": which one is meant is not guessed
            "set" if asks(cx, "other") => {
                cx.ask("set.duration", json!({ "name": "" }));
                Some(Reply::question(cx.msg("ask_duration", &[])))
            }
            "set" => set(cx, None),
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
            "keep" => Some(Reply::done(cx.msg(if running(cx).is_empty() { "none" } else { "kept" }, &[]))),
            "pause" | "resume" | "extend" | "restart" => Some(control(cx, intent, false)),
            "control.which" => {
                let action = cx.state["action"].as_str().unwrap_or("pause").to_string();
                Some(control(cx, &action, true))
            }
            "cancel" | "cancel.which" => Some(cancel(cx, intent == "cancel.which")),
            _ => None,
        }
    }
}

/// Whether the sentence without its duration is `what`, as the language's expression of that name describes it.
fn asks(cx: &Cx, what: &str) -> bool {
    let words = cx.utt.norms();
    let used = scan_duration(&words, cx.lang).map_or_else(|| vec![false; words.len()], |(_, used)| used);
    denied::is_about(cx, what, &words, &used)
}

fn running(cx: &Cx) -> Vec<Entry> {
    cx.store.all(Some(EntryKind::Timer)).into_iter().filter(|e| e.pending).collect()
}

/// `answering` carries the name from the first turn when this is the reply to "how long?".
fn set(cx: &mut Cx, answering: Option<String>) -> Option<Reply> {
    let norms = cx.utt.norms();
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
        // the host may have planned part of it
        cx.host.unschedule(&entry.id);
        cx.store.delete(&entry.id);
        let denied = *error == HostError::Denied;
        let key = match (denied, until.is_some()) {
            (true, false) => "not_set_denied",
            (true, true) => "not_set_until_denied",
            (false, false) => "not_set",
            (false, true) => "not_set_until",
        };
        let data = data::known(json!({"permission": denied.then_some(ring::PERMISSION)}));
        return Reply::failed(cx.msg(key, &[("duration", &duration)])).with_error(data::host_error(error), data);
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

/// What is left of the sentence once the duration and the skill's own words are gone: the timer's name.
fn name_in(cx: &Cx, used: &[bool]) -> String {
    let (noise, suffixes) = (cx.list("noise"), cx.list("name_suffix"));
    let mut parts = Vec::new();
    for (i, token) in cx.utt.tokens.iter().enumerate() {
        if used[i] || cx.lang.number(&token.norm).is_some() || token.norm.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        // "Nudeltimer" names the timer in one word
        if let Some(stem) = suffixes.iter().find_map(|s| token.norm.strip_suffix(s.as_str()).filter(|stem| stem.chars().count() >= 2)) {
            let stem = stem.trim_end_matches('-');
            parts.push(token.orig.chars().take(stem.chars().count()).collect::<String>());
            continue;
        }
        if !noise.contains(&token.norm) {
            parts.push(token.orig.clone());
        }
    }
    iris_core::text::capitalise(&parts.join(" "))
}

/// Whether the sentence names this timer: its name, or a word like "Nudeltimer" whose first part begins its name.
fn names(cx: &Cx, entry: &Entry, said: &str) -> bool {
    let Some(name) = label(cx, entry).map(|n| n.to_lowercase()) else { return false };
    said.contains(&name)
        || said.split(' ').any(|w| cx.list("name_suffix").iter().any(|s| w.strip_suffix(s.as_str()).is_some_and(|stem| stem.chars().count() >= 3 && name.starts_with(stem.trim_end_matches('-')))))
}

fn label(cx: &Cx, entry: &Entry) -> Option<String> {
    (entry.title != cx.msg("default_name", &[])).then(|| entry.title.clone())
}

/// A timer as a language model sees it: its name if it has one, what is left, and when it rings or that it is paused.
fn fact(cx: &Cx, timer: &Entry) -> Value {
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
    let mut timers = running(cx);
    if timers.is_empty() {
        return Reply::done(cx.msg("none", &[]));
    }
    // "Wie lange läuft der Nudeltimer noch?": only that one
    let said = cx.utt.norm.clone();
    let named: Vec<Entry> = timers.iter().filter(|t| names(cx, t, &said)).cloned().collect();
    if !named.is_empty() {
        timers = named;
    }
    show(cx, timers)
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
    let timers = running(cx);
    if timers.is_empty() {
        return Reply::done(cx.msg("none", &[]));
    }
    let said = cx.utt.norm.clone();
    let named: Vec<&Entry> = timers.iter().filter(|t| names(cx, t, &said)).collect();
    let all = cx.utt.tokens.iter().any(|t| cx.list("all").contains(&t.norm));
    let targets: Vec<&Entry> = if !named.is_empty() {
        named
    } else if all || timers.len() == 1 {
        timers.iter().collect()
    } else if answering {
        return Reply::failed(cx.msg("not_found", &[]));
    } else {
        let names = timers.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(", ");
        cx.ask("cancel.which", json!({}));
        return Reply::question(cx.msg("which", &[("names", &names)]));
    };
    let targets: Vec<Entry> = targets.into_iter().cloned().collect();
    remove(cx, targets)
}

/// Cancels `targets` and says so.
fn remove(cx: &mut Cx, targets: Vec<Entry>) -> Reply {
    let data = facts(cx, "cancelled", &targets);
    for t in &targets {
        cx.host.unschedule(&t.id);
        cx.store.delete(&t.id);
    }
    let text = match targets.as_slice() {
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

fn same_name(title: &str, label: &str) -> bool {
    title.trim().to_lowercase() == label.trim().to_lowercase()
}

/// The running timers an action means: the one with the `id`, whatever name stands beside it; otherwise those named
/// `label`, or all when there is no name. Several are meant only with `all`. Without it they are unclear: nothing
/// happens, and the model learns between which to ask.
fn chosen(cx: &Cx, args: &Args, all: bool) -> Result<Vec<Entry>, Box<Reply>> {
    let timers = running(cx);
    if timers.is_empty() {
        return Err(Box::new(Reply::done(cx.msg("none", &[])).with_error("not_found", choices(cx, "timers", &[]))));
    }
    let (fitting, all): (Vec<Entry>, bool) = match (args.text("id"), args.text("label")) {
        (Some(id), _) => (choice::named(&timers, |t| &t.id, id).into_iter().cloned().collect(), false),
        (None, Some(label)) => (timers.iter().filter(|t| same_name(&t.title, label)).cloned().collect(), all),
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
fn control(cx: &mut Cx, action: &str, answering: bool) -> Reply {
    let timers = running(cx);
    if timers.is_empty() {
        return Reply::done(cx.msg("none", &[]));
    }
    let said = cx.utt.norm.clone();
    let named: Vec<&Entry> = timers.iter().filter(|t| names(cx, t, &said)).collect();
    let target = match (named.as_slice(), timers.len()) {
        ([one], _) => (*one).clone(),
        ([], 1) => timers[0].clone(),
        _ if answering => return Reply::failed(cx.msg("not_found", &[])),
        _ => {
            let names = timers.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(", ");
            cx.ask("control.which", json!({ "action": action }));
            return Reply::question(cx.msg("which_control", &[("names", &names)]));
        }
    };
    let extra = if action == "extend" { scan_duration(&cx.utt.norms(), cx.lang).map(|(s, _)| s) } else { None };
    apply(cx, target, action, extra)
}

/// Pauses, resumes, extends (by `extra` seconds) or restarts `target` and says so.
fn apply(cx: &mut Cx, target: Entry, action: &str, extra: Option<i64>) -> Reply {
    let now = cx.now_ms();
    let mut entry = target;
    let paused = entry.remaining_ms > 0;
    let key = match action {
        "pause" if paused => "already_paused",
        "pause" => {
            entry.remaining_ms = entry.left_ms(now).max(1);
            "paused"
        }
        "resume" if !paused => "not_paused",
        "resume" => {
            entry.due_at = Some(now + entry.remaining_ms);
            entry.remaining_ms = 0;
            "resumed"
        }
        "extend" => {
            let Some(secs) = extra else {
                return Reply::failed(cx.msg("ask_more", &[])).with_error("missing_field", json!({"field": "seconds"}));
            };
            if paused {
                entry.remaining_ms += secs * 1000;
            } else {
                entry.due_at = Some(entry.due_at.unwrap_or(now) + secs * 1000);
            }
            "extended"
        }
        _ => {
            entry.due_at = Some(now + entry.duration_ms.max(1000));
            entry.remaining_ms = 0;
            "restarted"
        }
    };
    cx.store.put(entry.clone());
    // the host plans a running timer's alarm and shows a paused one as paused (remaining_ms > 0)
    let changed = !matches!(key, "already_paused" | "not_paused");
    let ring = if changed {
        cx.host.unschedule(&entry.id);
        ring::plan(cx.host, &entry)
    } else {
        Ring::OnTime
    };
    let more = extra.map(|s| describe_duration(s, cx.lang)).unwrap_or_default();
    let left = describe_duration(data::left_seconds(cx, &entry), cx.lang);
    // a timer that already was as asked: the model must not claim to have changed it
    let data = data::with(fact(cx, &entry), json!({"added_seconds": extra, "changed": (!changed).then_some(false)}));
    let data = data::with(data, ring.facts());
    let duration = describe_duration(entry.duration_ms / 1000, cx.lang);
    let name = entry.title.clone();
    let text = ring.told(cx.msg(key, &[("name", &name), ("left", &left), ("more", &more), ("duration", &duration)]), |key| cx.msg(key, &[]));
    Reply::done(text).with_data(data).with_card(Card::Timer { entry })
}
