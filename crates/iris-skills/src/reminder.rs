//! Reminders: create (in one sentence or guided, time first), list, delete.
//!
//! Where a reminder is kept is the user's choice (`reminder.destination`): in Iris itself, in
//! the task app, in the calendar, or in both of those. Iris' own reminders ring through the
//! host's scheduler; the others ring in the app they were given to. If that app cannot be
//! reached the reminder is kept in Iris and the reply says so — a reminder is never dropped. That holds for one the
//! phone will not ring for, too: it is kept, the reply says that it stays silent, and the app plans it again once it may.

mod act;
mod spoken;

use crate::denied::{self, about, answered, doubt, exception, nothing_repeats, ruled_out, unclear, Does, UNSURE};
use crate::{data, join, strip};
use iris_core::actions::Args;
use iris_core::time::{describe, resolve, scan, DayRef, HalfDay, Repeat, Resolved, TimeError, TimeExpr, Unclear};
use iris_core::{ring, Card, Cx, Entry, EntryKind, ExternalEvent, ExternalTask, HostError, Reply, Ring, Skill, Target, Utterance};
use serde_json::{json, Value};
use spoken::Spoken;

pub struct Reminder;

impl Skill for Reminder {
    fn manifest(&self) -> &'static str {
        include_str!("../data/reminder/skill.toml")
    }

    fn language(&self, code: &str) -> Option<&'static str> {
        match code {
            "de" => Some(include_str!("../data/reminder/de.toml")),
            "en" => Some(include_str!("../data/reminder/en.toml")),
            _ => None,
        }
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        act::act(action, args, cx)
    }

    fn resolve(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Result<Target, Box<Reply>>> {
        act::resolve(action, args, cx)
    }

    fn handle(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        match intent {
            // "not" about the reminder itself: nothing is made, and none is looked for that could be meant
            "create" | "move" | "snooze" | "delete" if about(cx, "leave").is_some() => Some(Reply::done(cx.msg("left_alone", &[]))),
            "create" => {
                // "do not forget …" is only a reminder when it names a time; "… put milk on the list" is not
                let weak = cx.list("weak").iter().any(|w| cx.utt.norm.starts_with(w.as_str()));
                if weak && scan(&cx.utt.norms(), cx.lang).expr.is_empty() {
                    return None;
                }
                Some(nothing_repeats(cx).or_else(|| not_clear(cx, Does::Write)).unwrap_or_else(|| create(cx, Draft::default())))
            }
            UNSURE => answered(cx),
            // "Nicht um 18 Uhr": asked once more
            "create.time" | "move.time" if denied::time_denied(cx, &scan(&cx.utt.norms(), cx.lang).used) => {
                let state = cx.state.clone();
                cx.ask(intent, state);
                Some(Reply::question(cx.msg("time_unclear", &[])))
            }
            "create.time" | "create.title" => {
                let draft: Draft = serde_json::from_value(cx.state.clone()).unwrap_or_default();
                Some(create(cx, draft))
            }
            "create.offered.confirm" => create_offered(cx),
            "move" => Some(not_clear(cx, Does::Write).unwrap_or_else(|| shift(cx, None, TimeExpr::default(), false))),
            "move.which" => {
                let expr: TimeExpr = serde_json::from_value(cx.state["time"].clone()).unwrap_or_default();
                Some(not_that_one(cx).unwrap_or_else(|| shift(cx, None, expr, true)))
            }
            "move.time" => {
                let id = cx.state["id"].as_str().map(str::to_string);
                Some(shift(cx, id, TimeExpr::default(), true))
            }
            "snooze" => not_clear(cx, Does::Write).or_else(|| snooze(cx)),
            "today" => Some(today(cx)),
            "list" => Some(list(cx)),
            "delete" => Some(not_clear(cx, Does::Delete).unwrap_or_else(|| delete(cx, false))),
            "delete.which" => Some(not_that_one(cx).unwrap_or_else(|| delete(cx, true))),
            "delete.confirm" => Some(delete_all(cx)),
            "delete.one.confirm" => delete_asked(cx),
            "event.confirm" if cx.lang.dialog.is_no(&cx.utt.norm) => Some(Reply::done(cx.lang.messages.get("cancelled", &[]))),
            "event.confirm" if !cx.lang.dialog.is_yes(&cx.utt.norm) => None,
            "event.confirm" => Some(write_event(cx)),
            _ => None,
        }
    }
}

/// The question what a "not" in the sentence means, unless it only rules out one time of two: then the time is asked for.
fn not_clear(cx: &mut Cx, does: Does) -> Option<Reply> {
    if ruled_out(cx).is_some() {
        return None;
    }
    let used = scan(&cx.utt.norms(), cx.lang).used;
    doubt(cx, does, &used)
}

/// The same for the answer to "which one?": a "not" in the title of a reminder is its name ("Nicht zu rauchen").
fn not_that_one(cx: &mut Cx) -> Option<Reply> {
    let mut of_name = scan(&cx.utt.norms(), cx.lang).used;
    open(cx).iter().for_each(|e| denied::mark_phrase(cx.utt, &e.title, &mut of_name));
    doubt(cx, Does::End, &of_name)
}

/// A reminder being put together over several turns.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Draft {
    title: String,
    time: TimeExpr,
    list_hint: Option<String>,
    /// Which answer is awaited: "time" or "title". Empty on the first turn.
    awaiting: String,
    /// The day that was named is not known, so the time is not complete without another.
    #[serde(default)]
    waits_for_day: bool,
}

fn create(cx: &mut Cx, mut draft: Draft) -> Reply {
    let norms = cx.utt.norms();
    let mut found = scan(&norms, cx.lang);
    match found.unclear {
        Some(Unclear::Day) if !cx.more_follows() => {
            draft.waits_for_day = true;
            found.expr = found.expr.without_day();
            found.used[found.unknown.clone()].fill(true);
        }
        Some(why) => return unclear(cx, why),
        None => {}
    }
    if let Some(end) = ruled_out(cx) {
        // with the time ruled out it asks; what it is about stands behind the other time
        found.expr = TimeExpr::default();
        found.used = (0..norms.len()).map(|i| i < end).collect();
        found.used[end..].copy_from_slice(&scan(&norms[end..], cx.lang).used);
    }
    let mut free: Vec<bool> = found.used.iter().map(|u| !u).collect();
    if let Some(m) = cx.expr("list_hint").and_then(|re| re.captures(&cx.utt.norm)) {
        draft.list_hint = m.name("a").or_else(|| m.name("b")).map(|x| x.as_str().to_string());
        for i in cx.utt.token_range(m.get(0).map(|x| x.range()).unwrap_or(0..0)) {
            free[i] = false;
        }
    }
    if draft.waits_for_day {
        // "am 24.12. um 8": asked for the day, the answer may change the time as well
        found.expr.merge(std::mem::take(&mut draft.time));
    }
    draft.time.merge(found.expr);
    let title_before = draft.title.clone();
    if draft.awaiting != "time" || draft.title.is_empty() {
        let tokens: Vec<usize> = cx.span("rest").filter(|i| free[*i]).collect();
        let said = cx.rewrite(&join(cx.utt, &strip(cx.utt, tokens, cx.list("drop"), cx.list("lead"), cx.list("trail"))));
        if !said.is_empty() {
            draft.title = said;
        }
    }
    if draft.waits_for_day && !draft.time.has_day() {
        draft.awaiting = "time".into();
        cx.ask("create.time", json!(draft));
        return Reply::question(cx.msg("ask_day", &[]));
    }
    draft.waits_for_day = false;
    // time first, then the name
    let resolved = match resolve(&draft.time, &cx.now, HalfDay::Nearest) {
        Ok(r) => r,
        Err(error) => {
            let key = match (error, draft.awaiting.as_str(), draft.title.is_empty()) {
                (TimeError::Past, _, _) => "time_past",
                (TimeError::Missing, "time", false) if title_before.is_empty() => "ask_time_for",
                (TimeError::Invalid, _, _) | (TimeError::Missing, "time", _) => "time_unclear",
                (TimeError::Missing, _, true) => "ask_time",
                (TimeError::Missing, _, false) => "ask_time_for",
            };
            let text = cx.msg(key, &[("title", &draft.title)]);
            draft.time = TimeExpr::default();
            draft.awaiting = "time".into();
            cx.ask("create.time", json!(draft));
            return Reply::question(text);
        }
    };
    if draft.title.is_empty() {
        draft.awaiting = "title".into();
        cx.ask("create.title", json!(draft));
        return Reply::question(cx.msg("ask_title", &[]));
    }
    save(cx, &draft, &resolved)
}

/// The answer to a reminder that was offered in place of something else, such as an alarm the clock app cannot take. It may
/// name another time: "Ja, aber um 8" is the offered day at eight.
fn create_offered(cx: &mut Cx) -> Option<Reply> {
    if cx.lang.dialog.is_no(&cx.utt.norm) {
        return Some(Reply::done(cx.lang.messages.get("cancelled", &[])));
    }
    // neither yes nor no: a new request, the offer is dropped
    let mut time = if cx.lang.dialog.is_yes(&cx.utt.norm) { TimeExpr::default() } else { about(cx, "accept")? };
    let at = jiff::Timestamp::from_millisecond(cx.state["at_ms"].as_i64()?).ok()?;
    let draft = Draft { title: cx.state["title"].as_str()?.to_string(), ..Draft::default() };
    let offered = Resolved { at, date_only: false, assumed_half_day: false, repeat: None };
    let resolved = if time.is_empty() {
        offered
    } else {
        if time.day.is_none() && time.relative_secs.is_none() {
            let day = at.to_zoned(cx.now.time_zone().clone()).date();
            time.day = Some(DayRef::Date { day: day.day() as u8, month: day.month() as u8, year: Some(day.year()) });
        }
        resolve(&time, &cx.now, HalfDay::AsSaid).ok()?
    };
    if resolved.at <= cx.now.timestamp() {
        cx.ask("create.time", json!(Draft { awaiting: "time".into(), ..draft }));
        return Some(Reply::question(cx.msg("time_past", &[])));
    }
    Some(save(cx, &draft, &resolved))
}

fn save(cx: &mut Cx, draft: &Draft, at: &Resolved) -> Reply {
    let due = at.at.as_millisecond();
    let when = describe(at.at, &cx.now, cx.lang, at.date_only);
    let repeat = at.repeat.as_ref().map(|r| r.code()).unwrap_or_default();
    let title = draft.title.as_str();
    let destination = cx.host.setting("reminder.destination").unwrap_or_else(|| "local".into());
    let to_tasks = |cx: &Cx| {
        let lists = cx.host.task_lists().unwrap_or_default();
        let list_id = draft.list_hint.as_ref().and_then(|hint| lists.iter().find(|l| l.name.to_lowercase().contains(hint.as_str()) || hint.contains(&l.name.to_lowercase()))).map(|l| l.id.clone());
        cx.host.create_task(&ExternalTask { title: title.into(), due_at: Some(due), date_only: at.date_only, list_id, repeat: repeat.clone() })
    };
    let to_calendar = |cx: &Cx| cx.host.create_event(&ExternalEvent { title: title.into(), start_at: due, minutes: 30, repeat: repeat.clone() });
    let list = matches!(destination.as_str(), "tasks" | "both").then(|| to_tasks(cx));
    // "both": the calendar only once the task app has it
    let calendar = match (destination.as_str(), &list) {
        ("calendar", _) | ("both", Some(Ok(_))) => Some(to_calendar(cx)),
        _ => None,
    };
    for (action, place) in [("task.create", &list), ("calendar.event", &calendar)] {
        if place.as_ref().is_some_and(may_be_there) {
            cx.lasting(action, json!({"title": title}));
        }
    }
    // the app that did not take it, or did not say so
    let missing = match (&list, &calendar) {
        (Some(place @ Err(_)), _) => Some((if may_be_there(place) { "unconfirmed" } else { "unreachable" }, "tasks")),
        (_, Some(place @ Err(_))) => Some((if may_be_there(place) { "unconfirmed" } else { "unreachable" }, "calendar")),
        _ => None,
    };
    let (list, calendar) = (list.and_then(Result::ok), calendar.and_then(Result::ok));
    let mut places = json!({"list": list, "calendar": calendar});
    if let Some((how, app)) = missing {
        places = data::with(places, json!({how: app, "saved_in": "iris"}));
    }
    let data = data::with(data::scheduled(cx, title, Some(due), &repeat), places);
    let outside = match (&list, &calendar) {
        _ if missing.is_some() => None,
        (Some(_), Some(_)) => Some("created_both"),
        (Some(_), None) => Some("created_tasks"),
        (None, Some(_)) => Some("created_calendar"),
        (None, None) => None,
    };
    if let Some(key) = outside {
        let (list, calendar) = (list.unwrap_or_default(), calendar.unwrap_or_default());
        return Reply::done(cx.msg(key, &[("title", title), ("when", &when), ("list", &list), ("calendar", &calendar)])).with_data(data);
    }
    let now = cx.now_ms();
    let mut entry = Entry::new(cx.new_id(), EntryKind::Reminder, title, now, &cx.host.zone());
    entry.due_at = Some(due);
    entry.repeat = repeat.clone();
    cx.store.put(entry.clone());
    cx.remember("last", &entry.id);
    let ring = ring::plan(cx.host, &entry);
    let data = data::with(data, ring.facts());
    // one that will not ring is saved, but Iris does not promise to remind of it
    let key = match (&ring, missing.is_some(), repeat.is_empty()) {
        (Ring::Silent(_), _, true) => "saved",
        (Ring::Silent(_), _, false) => "saved_repeat",
        (_, true, _) => "created_instead",
        (_, false, true) => "created",
        (_, false, false) => "created_repeat",
    };
    let every = at.repeat.as_ref().map(|r| r.spoken(cx.lang)).unwrap_or_default();
    let mut text = told(cx, &ring, key, &[("title", title), ("when", &when), ("repeat", &every)]);
    if let Some((how, app)) = missing {
        text = format!("{} {text}", cx.msg(&format!("{how}.{app}"), &[]));
    }
    Reply::done(text).with_data(data).with_card(Card::Entries { title: cx.msg("card_title", &[]), items: vec![entry] })
}

/// Whether another app has what it was given, or cannot tell: "undo" then means this, and not what came before.
fn may_be_there(place: &Result<String, HostError>) -> bool {
    matches!(place, Ok(_) | Err(HostError::Failed(_)))
}

/// The message `key`, and after it that the reminder will not ring, or not on time.
fn told(cx: &Cx, ring: &Ring, key: &str, args: &[(&str, &str)]) -> String {
    ring.told(cx.msg(key, args), |key| cx.msg(key, &[]))
}

fn open(cx: &Cx) -> Vec<Entry> {
    let mut all: Vec<Entry> = cx.store.all(Some(EntryKind::Reminder)).into_iter().filter(|e| e.pending).collect();
    all.sort_by_key(|e| e.due_at.unwrap_or(i64::MAX));
    all
}

fn spoken(cx: &Cx, entry: &Entry) -> String {
    let when = entry.due_at.and_then(|d| jiff::Timestamp::from_millisecond(d).ok()).map(|t| describe(t, &cx.now, cx.lang, false)).unwrap_or_default();
    cx.msg("item", &[("title", &entry.title), ("when", &when)])
}

fn facts(cx: &Cx, key: &str, items: &[Entry]) -> Value {
    json!({ key: items.iter().map(|e| data::reminder(cx, e)).collect::<Vec<_>>() })
}

fn list(cx: &mut Cx) -> Reply {
    let mut items = open(cx);
    let norms = cx.utt.norms();
    // "for tomorrow": only that day
    if let Some(DayRef::Offset(days)) = scan(&norms, cx.lang).expr.day {
        let day = cx.now.date().checked_add(jiff::ToSpan::days(days as i64)).unwrap_or(cx.now.date());
        items.retain(|e| e.due_at.and_then(|d| jiff::Timestamp::from_millisecond(d).ok()).is_some_and(|t| t.to_zoned(cx.now.time_zone().clone()).date() == day));
    }
    let data = facts(cx, "reminders", &items);
    if items.is_empty() {
        return Reply::done(cx.msg("none", &[])).with_data(data);
    }
    let wants_next = cx.list("next").iter().any(|p| cx.utt.norm.contains(p.as_str()));
    if wants_next {
        let first = items.remove(0);
        let when = spoken(cx, &first);
        let when = when.strip_prefix(&first.title).unwrap_or(&when).trim().to_string();
        return Reply::done(cx.msg("next", &[("title", &first.title), ("when", &when)])).with_card(Card::Entries { title: cx.msg("card_title", &[]), items: vec![first] });
    }
    let lines = items.iter().map(|e| spoken(cx, e)).collect::<Vec<_>>().join(", ");
    Reply::done(cx.messages.plural("list", items.len() as i64, &[("items", &lines)])).with_data(data).with_card(Card::Entries { title: cx.msg("card_title", &[]), items })
}

fn delete(cx: &mut Cx, answering: bool) -> Reply {
    let items = open(cx);
    if items.is_empty() {
        return Reply::done(cx.msg("none", &[]));
    }
    if let Some(reply) = exception(cx, &items) {
        return reply;
    }
    if cx.utt.tokens.iter().any(|t| cx.list("all").contains(&t.norm)) {
        cx.ask("delete.confirm", json!({}));
        return Reply::question(cx.messages.plural("confirm_all", items.len() as i64, &[]));
    }
    match spoken::find(cx, &items) {
        Spoken::Certain(entry) => remove(cx, &entry),
        Spoken::Perhaps(entry) => {
            cx.ask("delete.one.confirm", json!({"id": entry.id, "title": entry.title}));
            Reply::question(cx.msg("confirm_one", &[("title", &entry.title)])).with_card(Card::Entries { title: cx.msg("card_title", &[]), items: vec![entry] })
        }
        Spoken::Unclear if answering => Reply::failed(cx.msg("not_found", &[])),
        Spoken::Unclear => {
            cx.ask("delete.which", json!({}));
            Reply::question(cx.msg("which_delete", &[])).with_card(Card::Entries { title: cx.msg("card_title", &[]), items })
        }
    }
}

fn remove(cx: &mut Cx, entry: &Entry) -> Reply {
    cx.host.unschedule(&entry.id);
    cx.store.delete(&entry.id);
    Reply::done(cx.msg("deleted", &[("title", &entry.title)]))
}

/// The answer to "should I delete this one?". The yes is for the reminder in the question: if it is gone or has another
/// name by now, nothing is deleted. `None` for another sentence, which is then a request of its own.
fn delete_asked(cx: &mut Cx) -> Option<Reply> {
    if cx.lang.dialog.is_no(&cx.utt.norm) {
        return Some(Reply::done(cx.msg("kept_one", &[])));
    }
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return None;
    }
    let asked = open(cx).into_iter().find(|e| cx.state["id"] == e.id && cx.state["title"] == e.title);
    Some(match asked {
        Some(entry) => remove(cx, &entry),
        None => Reply::failed(cx.msg("not_found", &[])),
    })
}

/// The user said yes to "write this to the calendar?": the event is created, or the reply says it could not be.
fn write_event(cx: &mut Cx) -> Reply {
    let title = cx.state["title"].as_str().unwrap_or_default().to_string();
    let start_at = cx.state["at_ms"].as_i64().unwrap_or(0);
    let minutes = cx.state["minutes"].as_u64().unwrap_or(30) as u32;
    let when = jiff::Timestamp::from_millisecond(start_at).map(|t| describe(t, &cx.now, cx.lang, false)).unwrap_or_default();
    let place = cx.host.create_event(&ExternalEvent { title: title.clone(), start_at, minutes, repeat: String::new() });
    if may_be_there(&place) {
        cx.lasting("calendar.event", json!({"title": title}));
    }
    match place {
        Ok(calendar) => {
            let data = data::with(data::scheduled(cx, &title, Some(start_at), ""), json!({"minutes": minutes, "calendar": calendar}));
            Reply::done(cx.msg("created_calendar", &[("title", &title), ("when", &when), ("calendar", &calendar)])).with_data(data)
        }
        Err(error @ HostError::Failed(_)) => Reply::failed(cx.msg("calendar_unconfirmed", &[("title", &title)])).with_error(data::host_error(&error), json!({"unconfirmed": "calendar"})),
        Err(error) => Reply::failed(cx.msg("calendar_unreachable", &[])).with_error(data::host_error(&error), json!({})),
    }
}

fn delete_all(cx: &mut Cx) -> Reply {
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return Reply::done(cx.msg("kept", &[]));
    }
    let items = open(cx);
    for e in &items {
        cx.host.unschedule(&e.id);
        cx.store.delete(&e.id);
    }
    Reply::done(cx.messages.plural("deleted_all", items.len() as i64, &[]))
}

/// Moves a reminder to another time: "verschiebe die Erinnerung Oma auf 18 Uhr". `answering` is true
/// when this utterance answers one of the skill's own questions.
fn shift(cx: &mut Cx, id: Option<String>, mut expr: TimeExpr, answering: bool) -> Reply {
    let found = scan(&cx.utt.norms(), cx.lang);
    let items = open(cx);
    // the day may be a part of its title: "Verschiebe die Reise nächste Woche auf 9 Uhr"
    let unknown = cx.utt.norms()[found.unknown.clone()].join(" ");
    let in_title = !unknown.is_empty() && items.iter().any(|e| Utterance::new(&e.title, cx.lang).norm.contains(&unknown));
    if let Some(why) = found.unclear.filter(|why| *why != Unclear::Day || !in_title) {
        return unclear(cx, why);
    }
    let repeat = found.expr.repeat.as_ref().map(Repeat::code);
    if id.is_none() || cx.state.is_null() || expr.is_empty() {
        expr.merge(found.expr.clone());
    }
    if id.is_some() && expr.is_empty() {
        expr.merge(found.expr);
    }
    if items.is_empty() {
        return Reply::done(cx.msg("none", &[]));
    }
    let said = cx.utt.norm.clone();
    let target = id
        .and_then(|id| items.iter().find(|e| e.id == id).cloned())
        .or_else(|| crate::named(&items, &said).cloned())
        .or_else(|| (items.len() == 1).then(|| items[0].clone()));
    let Some(target) = target else {
        if answering {
            return Reply::failed(cx.msg("not_found", &[]));
        }
        cx.ask("move.which", json!({ "time": expr }));
        return Reply::question(cx.msg("which_move", &[])).with_card(Card::Entries { title: cx.msg("card_title", &[]), items });
    };
    // moving changes the time and not the days it repeats on
    if repeat.is_some_and(|code| code != target.repeat) {
        return unclear(cx, Unclear::Rhythm);
    }
    let resolved = match resolve(&expr, &cx.now, HalfDay::Nearest) {
        Ok(r) => r,
        Err(error) => {
            let key = match error {
                TimeError::Past => "time_past",
                TimeError::Invalid => "time_unclear",
                TimeError::Missing => "ask_move_time",
            };
            cx.ask("move.time", json!({ "id": target.id }));
            return Reply::question(cx.msg(key, &[("title", &target.title)]));
        }
    };
    // only a clock time ("auf 9 Uhr"): the same day as before, at the half of the day nearest the old time
    let at = same_day(&expr, &target, &cx.now).unwrap_or(resolved.at);
    let resolved = Resolved { at, ..resolved };
    relocate(cx, target, resolved.at)
}

/// A new title for a reminder; its time and repetition stay. One that is still to come rings with the new title.
fn rename(cx: &mut Cx, target: Entry, title: &str) -> Reply {
    let old = target.title.clone();
    let renamed = Entry { title: title.to_string(), ..target };
    cx.store.put(renamed.clone());
    let ring = if renamed.pending && renamed.due_at.is_some_and(|d| d > cx.now_ms()) {
        cx.host.unschedule(&renamed.id);
        ring::plan(cx.host, &renamed)
    } else {
        Ring::OnTime
    };
    cx.remember("last", &renamed.id);
    let data = data::with(data::reminder(cx, &renamed), json!({"was": old}));
    let data = data::with(data, ring.facts());
    Reply::done(told(cx, &ring, "renamed", &[("old", &old), ("title", &renamed.title)])).with_data(data).with_card(Card::Entries { title: cx.msg("card_title", &[]), items: vec![renamed] })
}

/// Moves `target` to `at` and says so.
fn relocate(cx: &mut Cx, target: Entry, at: jiff::Timestamp) -> Reply {
    let was = target.due_at.and_then(|ms| data::local(cx, ms));
    let mut moved = target;
    moved.due_at = Some(at.as_millisecond());
    cx.host.unschedule(&moved.id);
    cx.store.put(moved.clone());
    let ring = ring::plan(cx.host, &moved);
    cx.remember("last", &moved.id);
    let when = describe(at, &cx.now, cx.lang, false);
    let data = data::with(data::reminder(cx, &moved), json!({"was": was}));
    let data = data::with(data, ring.facts());
    Reply::done(told(cx, &ring, "moved", &[("title", &moved.title), ("when", &when)])).with_data(data).with_card(Card::Entries { title: cx.msg("card_title", &[]), items: vec![moved] })
}

/// "Erinnere mich in 10 Minuten nochmal": the reminder that just rang, again later (ten minutes unless said).
fn snooze(cx: &mut Cx) -> Option<Reply> {
    let found = scan(&cx.utt.norms(), cx.lang);
    // a sentence that names a new thing to be reminded of is a new reminder
    let free: Vec<usize> = (0..cx.utt.len()).filter(|i| !found.used[*i]).collect();
    let title = join(cx.utt, &strip(cx.utt, free, cx.list("drop"), cx.list("lead"), cx.list("trail")));
    if !title.is_empty() {
        return Some(create(cx, Draft::default()));
    }
    snooze_by(cx, found.expr.relative_secs.unwrap_or(600))
}

/// The reminder that just rang (or was made last), again after `secs` seconds. `None` when there is none.
fn snooze_by(cx: &mut Cx, secs: i64) -> Option<Reply> {
    const WINDOW_MS: i64 = 30 * 60_000;
    let id = cx.recall("fired", WINDOW_MS).or_else(|| cx.recall("last", WINDOW_MS))?;
    let entry = cx.store.get(&id)?;
    let at = cx.now.timestamp().checked_add(jiff::ToSpan::seconds(secs)).ok()?;
    let mut again = if entry.repeat.is_empty() {
        entry.clone()
    } else {
        // a series keeps its own schedule: the snoozed ring is a one-off copy
        let mut copy = entry.clone();
        copy.id = cx.new_id();
        copy.repeat = String::new();
        copy
    };
    again.due_at = Some(at.as_millisecond());
    again.pending = true;
    cx.host.unschedule(&again.id);
    cx.store.put(again.clone());
    let ring = ring::plan(cx.host, &again);
    let duration = iris_core::time::describe_duration(secs, cx.lang);
    let data = data::with(data::reminder(cx, &again), json!({"seconds": secs}));
    let data = data::with(data, ring.facts());
    let key = if matches!(ring, Ring::Silent(_)) { "saved" } else { "snoozed" };
    let when = describe(at, &cx.now, cx.lang, false);
    Some(Reply::done(told(cx, &ring, key, &[("title", &again.title), ("duration", &duration), ("when", &when)])).with_data(data))
}

/// "Was muss ich heute tun?": today's reminders and how much is still open on the lists.
fn today(cx: &mut Cx) -> Reply {
    let tz = cx.now.time_zone().clone();
    let day = cx.now.date();
    let mut due: Vec<Entry> = open(cx).into_iter().filter(|e| e.due_at.and_then(|d| jiff::Timestamp::from_millisecond(d).ok()).is_some_and(|t| t.to_zoned(tz.clone()).date() == day)).collect();
    due.sort_by_key(|e| e.due_at);
    let open_items = cx.store.all(Some(EntryKind::ListItem)).into_iter().filter(|e| e.pending).count();
    if due.is_empty() && open_items == 0 {
        return Reply::done(cx.msg("nothing_today", &[]));
    }
    let mut said = String::new();
    if !due.is_empty() {
        let lines: Vec<String> = due
            .iter()
            .map(|e| {
                let z = jiff::Timestamp::from_millisecond(e.due_at.unwrap_or(0)).unwrap_or(jiff::Timestamp::UNIX_EPOCH).to_zoned(tz.clone());
                let time = cx.lang.format.clock.replace("{h}", &z.hour().to_string()).replace("{mm}", &format!("{:02}", z.minute()));
                cx.msg("today_at", &[("title", &e.title), ("time", &time)])
            })
            .collect();
        said = cx.msg("today_reminders", &[("items", &lines.join(", "))]);
    }
    if open_items > 0 {
        if !said.is_empty() {
            said.push(' ');
        }
        said.push_str(&cx.messages.plural("today_open", open_items as i64, &[]));
    }
    let reply = Reply::done(said);
    if due.is_empty() { reply } else { reply.with_card(Card::Entries { title: cx.msg("card_title", &[]), items: due }) }
}

/// The reminder's own day at the clock time said, when nothing but a clock time was said and that is still ahead.
fn same_day(expr: &TimeExpr, target: &Entry, now: &jiff::Zoned) -> Option<jiff::Timestamp> {
    let clock = expr.clock.as_ref()?;
    if expr.day.is_some() || expr.relative_secs.is_some() {
        return None;
    }
    let old = jiff::Timestamp::from_millisecond(target.due_at?).ok()?.to_zoned(now.time_zone().clone());
    let mut hours = vec![clock.hour];
    if !clock.exact && (1..12).contains(&clock.hour) {
        hours.push(clock.hour + 12);
    }
    hours
        .into_iter()
        .filter_map(|h| old.date().at(h as i8, clock.minute as i8, 0, 0).to_zoned(now.time_zone().clone()).ok())
        .filter(|z| z.timestamp() > now.timestamp())
        .min_by_key(|z| (z.timestamp().as_second() - old.timestamp().as_second()).abs())
        .map(|z| z.timestamp())
}
