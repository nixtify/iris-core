//! Keeping a new reminder where the user wants it, and saying what became of it.

use super::{told, Draft};
use crate::data;
use iris_core::time::{describe, Resolved};
use iris_core::{ring, Card, Cx, Entry, EntryKind, ExternalEvent, ExternalTask, Reply, Ring};
use serde_json::{json, Value};

/// One reminder that is kept now.
struct Kept {
    /// The message that says so.
    key: &'static str,
    when: String,
    repeat: String,
    list: String,
    calendar: String,
    /// The app that should have got it: "tasks" or "calendar".
    unreachable: Option<&'static str>,
    ring: Ring,
    /// The one of Iris, `None` when another app has it.
    entry: Option<Entry>,
    data: Value,
}

impl Kept {
    /// What to say about it, with `when` as its time.
    fn text(&self, cx: &Cx, title: &str, when: &str) -> String {
        let text = told(cx, &self.ring, self.key, &[("title", title), ("when", when), ("repeat", &self.repeat), ("list", &self.list), ("calendar", &self.calendar)]);
        match self.unreachable {
            Some(app) => format!("{} {text}", cx.msg(&format!("unreachable.{app}"), &[])),
            None => text,
        }
    }
}

pub(super) fn save(cx: &mut Cx, draft: &Draft, at: &Resolved) -> Reply {
    save_all(cx, draft, std::slice::from_ref(at))
}

/// Keeps a reminder of the same name for each of `times` ("um 7 und um 19 Uhr").
pub(super) fn save_all(cx: &mut Cx, draft: &Draft, times: &[Resolved]) -> Reply {
    let mut kept: Vec<Kept> = times.iter().map(|at| keep(cx, draft, at)).collect();
    let title = draft.title.as_str();
    // the same became of all of them: said once, with all times
    let same = kept.windows(2).all(|two| two[0].text(cx, title, "") == two[1].text(cx, title, ""));
    let text = if same {
        let when: Vec<&str> = kept.iter().map(|k| k.when.as_str()).collect();
        kept.first().map(|k| k.text(cx, title, &cx.lang.format.list(&when))).unwrap_or_default()
    } else {
        kept.iter().map(|k| k.text(cx, title, &k.when)).collect::<Vec<_>>().join(" ")
    };
    let data = if kept.len() == 1 { kept[0].data.take() } else { json!({"reminders": kept.iter_mut().map(|k| k.data.take()).collect::<Vec<_>>()}) };
    let reply = Reply::done(text).with_data(data);
    let items: Vec<Entry> = kept.into_iter().filter_map(|k| k.entry).collect();
    if items.is_empty() {
        return reply;
    }
    reply.with_card(Card::Entries { title: cx.msg("card_title", &[]), items })
}

fn keep(cx: &mut Cx, draft: &Draft, at: &Resolved) -> Kept {
    let due = at.at.as_millisecond();
    let when = describe(at.at, &cx.now, cx.lang, at.date_only);
    let repeat = at.repeat.as_ref().map(|r| r.code()).unwrap_or_default();
    let every = at.repeat.as_ref().map(|r| r.spoken(cx.lang)).unwrap_or_default();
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
    let unreachable = match (&list, &calendar) {
        (Some(Err(_)), _) => Some("tasks"),
        (_, Some(Err(_))) => Some("calendar"),
        _ => None,
    };
    let (list, calendar) = (list.and_then(Result::ok), calendar.and_then(Result::ok));
    for (action, place) in [("task.create", &list), ("calendar.event", &calendar)] {
        if place.is_some() {
            cx.lasting(action, json!({"title": title}));
        }
    }
    let places = json!({"list": list, "calendar": calendar, "unreachable": unreachable, "saved_in": unreachable.map(|_| "iris")});
    let data = data::with(data::scheduled(cx, title, Some(due), &repeat), places);
    let outside = match (&list, &calendar) {
        _ if unreachable.is_some() => None,
        (Some(_), Some(_)) => Some("created_both"),
        (Some(_), None) => Some("created_tasks"),
        (None, Some(_)) => Some("created_calendar"),
        (None, None) => None,
    };
    let (list, calendar) = (list.unwrap_or_default(), calendar.unwrap_or_default());
    if let Some(key) = outside {
        return Kept { key, when, repeat: every, list, calendar, unreachable, ring: Ring::OnTime, entry: None, data };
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
    let key = match (&ring, unreachable.is_some(), repeat.is_empty()) {
        (Ring::Silent(_), _, true) => "saved",
        (Ring::Silent(_), _, false) => "saved_repeat",
        (_, true, _) => "created_instead",
        (_, false, true) => "created",
        (_, false, false) => "created_repeat",
    };
    Kept { key, when, repeat: every, list, calendar, unreachable, ring, entry: Some(entry), data }
}
