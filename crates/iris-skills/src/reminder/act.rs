//! The typed actions of the reminder skill (`Skill::act`): reminders, a task for the task app and a calendar entry, with
//! the values the registry checked. Nothing is read from a sentence here; the dialog is in the parent module.

use super::*;

pub(super) fn act(action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
    let title = args.text("title").map(str::to_string);
    let at = args.at_ms().and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok());
    Some(match action {
        "reminder.create" => {
            let draft = Draft { title: title?, ..Draft::default() };
            let repeat = match args.text("repeat") {
                Some("daily") => Some(iris_core::time::Repeat::Daily),
                Some("weekdays") => Some(iris_core::time::Repeat::Weekdays),
                Some("weekly") => Some(iris_core::time::Repeat::Weekly),
                _ => None,
            };
            // certain weekdays win over a plain repetition
            let days = args.weekdays("days");
            let repeat = if days.is_empty() { repeat } else { Some(iris_core::time::Repeat::Days(days)) };
            save(cx, &draft, &Resolved { at: at?, date_only: false, assumed_half_day: false, repeat })
        }
        "reminder.show" => list(cx),
        "reminder.snooze" => match snooze_by(cx, args.int("seconds").unwrap_or(600)) {
            Some(reply) => reply,
            None => Reply::failed(cx.msg("not_found", &[])).with_error("not_found", json!({})),
        },
        "reminder.delete" => match picked(cx, &title?) {
            Ok(entry) => {
                cx.host.unschedule(&entry.id);
                cx.store.delete(&entry.id);
                Reply::done(cx.msg("deleted", &[("title", &entry.title)])).with_data(data::reminder(cx, &entry))
            }
            Err(reply) => *reply,
        },
        "reminder.move" => match picked(cx, &title?) {
            Ok(entry) => relocate(cx, entry, at?),
            Err(reply) => *reply,
        },
        "reminder.rename" => match picked(cx, &title?) {
            Ok(entry) => rename(cx, entry, args.text("new_title")?),
            Err(reply) => *reply,
        },
        // the agent only gets here after the user confirmed
        "reminder.clear" => {
            let items = open(cx);
            let data = json!({"deleted": items.len()});
            if items.is_empty() {
                return Some(Reply::done(cx.msg("none", &[])).with_data(data));
            }
            for e in &items {
                cx.host.unschedule(&e.id);
                cx.store.delete(&e.id);
            }
            Reply::done(cx.messages.plural("deleted_all", items.len() as i64, &[])).with_data(data)
        }
        "task.create" => create_task(cx, &title?, args.text("date").and_then(|d| d.parse().ok())),
        "calendar.event" => {
            let minutes = args.int("minutes").unwrap_or(30);
            let (title, at_ms) = (title?, args.at_ms()?);
            let when = describe(at?, &cx.now, cx.lang, false);
            let event = json!({ "title": title, "at_ms": at_ms, "minutes": minutes });
            // the calendar is written only after the user said yes: here, or before the assistant called the tool
            if cx.confirmed() {
                cx.state = event;
                return Some(write_event(cx));
            }
            cx.ask("event.confirm", event);
            let data = data::with(data::scheduled(cx, &title, Some(at_ms), ""), json!({"minutes": minutes}));
            Reply::question(cx.msg("ask_event", &[("title", &title), ("when", &when)])).with_error("needs_confirmation", data)
        }
        _ => return None,
    })
}

/// A task for the task app, due on a day or without a date.
fn create_task(cx: &mut Cx, title: &str, date: Option<jiff::civil::Date>) -> Reply {
    let due = date.and_then(|d| d.at(9, 0, 0, 0).to_zoned(cx.now.time_zone().clone()).ok()).map(|z| z.timestamp());
    let task = ExternalTask { title: title.into(), due_at: due.map(|t| t.as_millisecond()), date_only: date.is_some(), list_id: None, repeat: String::new() };
    match cx.host.create_task(&task) {
        Ok(list) => {
            let when = due.map(|t| describe(t, &cx.now, cx.lang, true)).unwrap_or_default();
            let text = cx.msg(if due.is_some() { "created_tasks" } else { "created_tasks_undated" }, &[("title", title), ("when", &when), ("list", &list)]);
            Reply::done(text).with_data(data::known(json!({"title": title, "date": date.map(|d| d.to_string()), "list": list})))
        }
        Err(error) => Reply::failed(cx.msg("tasks_unreachable", &[])).with_error(data::host_error(&error), json!({})),
    }
}

/// The open reminder an action names by title, or the reply that says why there is none: with those that fit when
/// there are several.
fn picked(cx: &Cx, title: &str) -> Result<Entry, Box<Reply>> {
    let items = open(cx);
    match crate::by_title(&items, title) {
        Ok(entry) => Ok(entry.clone()),
        Err(crate::Miss::None) => Err(Box::new(Reply::failed(cx.msg("not_found", &[])).with_error("not_found", json!({})))),
        Err(crate::Miss::Several(fitting)) => {
            Err(Box::new(Reply::failed(cx.lang.messages.get("action_unclear", &[])).with_error("ambiguous", facts(cx, "choices", &fitting))))
        }
    }
}
