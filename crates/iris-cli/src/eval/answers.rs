//! What the eval phone answers to its own actions (`Phone::call`), from the world's data and in the shapes of
//! docs/AI_INTEGRATION.md ("What the phone returns"). The arguments filter the data as the app does, so a model that
//! asks for the wrong day gets that day's data and the checks see it.

use super::world::State;
use jiff::civil::Date;
use jiff::ToSpan;
use serde_json::{json, Value};

/// The app reads no more events at once and says so.
const MOST_EVENTS: usize = 26;

/// The answer to `action` with its checked `args`.
pub fn answer(s: &mut State, action: &str, args: &Value) -> Value {
    let today = today(s);
    let date = |name: &str| args.get(name).and_then(Value::as_str).and_then(|d| d.parse::<Date>().ok()).unwrap_or(today);
    let int = |name: &str, default: i64| args.get(name).and_then(Value::as_i64).unwrap_or(default);
    let text = |name: &str| args.get(name).and_then(Value::as_str).map(str::to_lowercase);
    let w = &s.world;
    if let Some(fixed) = w.answers.get(action) {
        return fixed.clone();
    }
    if let Some(school) = super::school::answer(w, action, args, today, &s.local(s.now_ms)) {
        return school;
    }
    match action {
        "calendar.show" => {
            let range: Vec<String> = span(date("date"), int("days", 1)).map(|d| d.to_string()).collect();
            let all = calendar(s);
            // one that began before is there as long as it lasts
            let within = |e: &super::case::Event| range.last().is_some_and(|last| &e.date <= last) && e.end_date.as_ref().unwrap_or(&e.date) >= &range[0];
            let mut events: Vec<&super::case::Event> = all.iter().filter(|e| within(e)).collect();
            events.sort_by_key(|e| format!("{}T{}", e.date, e.start));
            let mut read = json!({"ok": true, "events": events.iter().take(MOST_EVENTS).collect::<Vec<_>>()});
            if events.len() > MOST_EVENTS {
                read["more"] = json!(true);
            }
            read
        }
        "calendar.next" => {
            let now = s.local(s.now_ms);
            let all = calendar(s);
            let mut later: Vec<&super::case::Event> = all.iter().filter(|e| format!("{}T{}", e.date, e.start) > now).collect();
            later.sort_by_key(|e| format!("{}T{}", e.date, e.start));
            json!({"ok": true, "event": later.first()})
        }
        "weather.show" => {
            let day = date("date").to_string();
            match w.weather.days.iter().find(|d| d.date == day) {
                Some(d) => json!({"ok": true, "place": w.weather.place, "date": d.date, "condition": d.condition, "temperature": d.temperature, "low": d.low, "high": d.high, "rain_chance": d.rain_chance}),
                None => json!({"ok": false, "error": "unavailable"}),
            }
        }
        "weather.forecast" => {
            let range: Vec<String> = span(today, int("days", 7)).map(|d| d.to_string()).collect();
            let days: Vec<&super::case::WeatherDay> = w.weather.days.iter().filter(|d| range.contains(&d.date)).collect();
            json!({"ok": true, "place": w.weather.place, "unit": w.weather.unit, "days": sorted(days, |d| d.date.clone())})
        }
        "weather.hourly" => {
            // from the hour that is running now, as many hours as asked
            let start = s.local(s.now_ms - s.now_ms.rem_euclid(3_600_000));
            let end = s.local(s.now_ms - s.now_ms.rem_euclid(3_600_000) + int("hours", 12) * 3_600_000);
            let mut hours: Vec<&super::case::WeatherHour> = w.weather.hours.iter().filter(|h| h.time >= start && h.time < end).collect();
            hours.sort_by_key(|h| h.time.clone());
            let hours: Vec<Value> = hours.iter().map(|h| json!({"time": h.time, "temperature": h.temperature, "condition": h.condition, "rain_chance": h.rain_chance})).collect();
            json!({"ok": true, "place": w.weather.place, "unit": w.weather.unit, "hours": hours})
        }
        "task.show" => {
            // as the tool tells the model: from `date` on for `days` days, without a date the open tasks
            let range: Option<Vec<String>> = args.get("date").is_some().then(|| span(date("date"), int("days", 1)).map(|d| d.to_string()).collect());
            let shown = |t: &super::case::Task| match &range {
                Some(days) => t.due.as_ref().is_some_and(|d| days.iter().any(|day| d.starts_with(day.as_str()))),
                None => !t.done,
            };
            let tasks: Vec<Value> = task_app(s).iter().filter(|t| shown(t)).map(|t| json!({"title": t.title, "due": t.due, "done": t.done})).collect();
            json!({"ok": true, "tasks": tasks})
        }
        "day.overview" => overview(s, args),
        "memory.recall" => {
            let about = text("about").unwrap_or_default();
            let words: Vec<&str> = about.split_whitespace().filter(|w| w.chars().count() >= 3).collect();
            let facts: Vec<&String> = s.facts.iter().filter(|f| words.is_empty() || words.iter().any(|w| f.to_lowercase().contains(w))).collect();
            json!({"ok": true, "facts": facts})
        }
        "memory.remember" => match args.get("fact").and_then(Value::as_str) {
            Some(fact) => {
                s.facts.push(fact.to_string());
                json!({"ok": true})
            }
            None => json!({"ok": false, "error": "failed"}),
        },
        "memory.forget" => {
            let fact = text("fact").unwrap_or_default();
            // as on the phone: only the entry itself is forgotten, one that is merely similar is offered
            if let Some(i) = s.facts.iter().position(|f| f.to_lowercase() == fact) {
                return json!({"ok": true, "fact": s.facts.remove(i)});
            }
            let similar: Vec<&String> = s.facts.iter().filter(|f| f.to_lowercase().contains(&fact)).collect();
            if similar.is_empty() {
                json!({"ok": false, "error": "not_found"})
            } else {
                json!({"ok": false, "error": "ambiguous", "choices": similar})
            }
        }
        _ => json!({"ok": false, "error": "unavailable"}),
    }
}

/// The parts of one day, each as its own action answers it. What the case takes away (`missing`) is not set up and left
/// out, except the calendar: there a permission is missing, and the answer says so.
fn overview(s: &mut State, args: &Value) -> Value {
    let day = today(s).checked_add(i64::from(args.get("tomorrow").and_then(Value::as_bool).unwrap_or(false)).days()).unwrap_or_default();
    let date = json!({"date": day.to_string()});
    let has = |s: &State, name: &str| !s.world.missing.iter().any(|m| m == name);
    if !["weather", "school", "calendar_read", "tasks"].iter().any(|part| has(s, part)) {
        return json!({"ok": false, "error": "unavailable"});
    }
    // this phone has no clock app, so no alarm is set
    let mut parts = json!({"ok": true, "date": day.to_string(), "alarm": null});
    let mut unread = json!({});
    if has(s, "weather") {
        let mut weather = answer(s, "weather.show", &date);
        if weather["ok"] == true {
            weather.as_object_mut().map(|w| w.remove("ok"));
            parts["weather"] = weather;
        } else {
            unread["weather"] = weather["error"].take();
        }
    }
    for (name, capability, action, place) in [("lessons", "school", "school.timetable", "/days/0/lessons"), ("events", "calendar_read", "calendar.show", "/events"), ("tasks", "tasks", "task.show", "/tasks")] {
        if !has(s, capability) {
            if name == "events" {
                unread[name] = json!("denied");
            }
            continue;
        }
        let read = answer(s, action, &date);
        match read["error"].as_str() {
            None => parts[name] = read.pointer(place).cloned().unwrap_or(json!([])),
            // not set up after all, which is not worth a word
            Some("unavailable") => {}
            Some(code) => unread[name] = json!(code),
        }
        if let Some(code) = read.pointer("/missing/exams") {
            unread["exams"] = code.clone();
        }
        if read["more"] == true {
            parts["more_events"] = json!(true);
        }
    }
    if unread != json!({}) {
        parts["missing"] = unread;
    }
    parts
}

/// The calendar as the phone reads it: the world's events and the ones the core wrote during the case.
fn calendar(s: &State) -> Vec<super::case::Event> {
    let written = s.events.iter().map(|e| {
        let (start, end) = (s.local(e.start_at), s.local(e.start_at + i64::from(e.minutes) * 60_000));
        let time = |t: &str| t.get(11..).unwrap_or_default().to_string();
        super::case::Event { date: start.chars().take(10).collect(), start: time(&start), end: time(&end), title: e.title.clone(), all_day: false, end_date: Some(end.chars().take(10).collect()).filter(|d: &String| !start.starts_with(d.as_str())) }
    });
    s.world.events.iter().cloned().chain(written).collect()
}

/// The task app as the phone reads it: the world's tasks and the ones the core gave it during the case.
fn task_app(s: &State) -> Vec<super::case::Task> {
    let given = s.tasks.iter().map(|(t, _)| {
        let due = t.due_at.map(|ms| s.local(ms)).map(|d| if t.date_only { d.chars().take(10).collect() } else { d });
        super::case::Task { title: t.title.clone(), due, done: false }
    });
    s.world.tasks.iter().cloned().chain(given).collect()
}

fn today(s: &State) -> Date {
    s.local(s.now_ms).get(..10).and_then(|d| d.parse().ok()).unwrap_or_default()
}

/// `days` days from `first` on (at least one).
pub(super) fn span(first: Date, days: i64) -> impl Iterator<Item = Date> {
    (0..days.max(1)).filter_map(move |i| first.checked_add(i.days()).ok())
}

pub(super) fn sorted<T: serde::Serialize>(mut items: Vec<&T>, key: impl Fn(&T) -> String) -> Value {
    items.sort_by_key(|i| key(i));
    json!(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::case::Case;

    fn state(world: &str) -> State {
        State::new(Case::parse(&format!("[[turn]]\nsay = \"x\"\n{world}")).unwrap().world).unwrap()
    }

    const SCHOOL: &str = r#"
[[world.lessons]]
date = "2026-11-19"
start = "08:00"
end = "08:45"
subject = "Mathe"
"#;

    #[test]
    fn the_hours_start_with_the_running_hour() {
        let mut s = state("[world.weather]\nplace = \"Musterstadt\"\nunit = \"celsius\"\n[[world.weather.hours]]\ntime = \"2026-11-18T13:00\"\ntemperature = 9.0\ncondition = \"cloudy\"\nrain_chance = 10\n[[world.weather.hours]]\ntime = \"2026-11-18T14:00\"\ntemperature = 8.0\ncondition = \"rain\"\nrain_chance = 80\n[[world.weather.hours]]\ntime = \"2026-11-19T07:00\"\ntemperature = 3.0\ncondition = \"rain\"\nrain_chance = 70\n");
        let a = answer(&mut s, "weather.hourly", &json!({"hours": 2}));
        assert_eq!(a["hours"], json!([{"time": "2026-11-18T14:00", "temperature": 8.0, "condition": "rain", "rain_chance": 80}]));
        assert_eq!(answer(&mut s, "weather.hourly", &json!({"hours": 24}))["hours"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn the_calendar_shows_what_the_core_wrote_into_it() {
        let mut s = state("[[world.events]]\ndate = \"2026-11-20\"\nstart = \"10:00\"\nend = \"11:00\"\ntitle = \"Zahnarzt\"");
        let at = crate::eval::world::local_ms("2026-11-20T09:00", "Europe/Berlin").unwrap();
        s.events.push(iris_core::ExternalEvent { title: "Zähne putzen".into(), start_at: at, minutes: 15, repeat: String::new() });
        let a = answer(&mut s, "calendar.show", &json!({"date": "2026-11-20"}));
        assert_eq!(a["events"][0], json!({"date": "2026-11-20", "start": "09:00", "end": "09:15", "title": "Zähne putzen", "all_day": false}));
        assert_eq!(a["events"][1]["title"], "Zahnarzt");
        assert_eq!(answer(&mut s, "calendar.next", &json!({}))["event"]["title"], "Zähne putzen");
    }

    #[test]
    fn a_full_calendar_and_events_over_several_days_say_so() {
        let camp = "[[world.events]]\ndate = \"2026-11-20\"\nend_date = \"2026-11-22\"\nall_day = true\ntitle = \"Zeltlager\"\n";
        let a = answer(&mut state(camp), "calendar.show", &json!({"date": "2026-11-20"}));
        assert_eq!(a, json!({"ok": true, "events": [{"date": "2026-11-20", "start": null, "end": null, "title": "Zeltlager", "all_day": true, "end_date": "2026-11-22"}]}));
        for (day, there) in [("2026-11-19", 0), ("2026-11-22", 1), ("2026-11-23", 0)] {
            let a = answer(&mut state(camp), "calendar.show", &json!({"date": day}));
            assert_eq!(a["events"].as_array().unwrap().len(), there, "{day}");
        }
        let a = answer(&mut state(&camp.replace("11-20", "11-19").repeat(27)), "day.overview", &json!({"tomorrow": true}));
        assert_eq!((a["events"].as_array().unwrap().len(), a["more_events"].as_bool()), (26, Some(true)));
        let a = answer(&mut state(&camp.repeat(27)), "calendar.show", &json!({"date": "2026-11-20"}));
        assert_eq!((a["events"].as_array().unwrap().len(), a["more"].as_bool()), (26, Some(true)));
    }

    #[test]
    fn the_task_app_shows_open_tasks_and_what_the_core_gave_it() {
        let mut s = state("[[world.tasks]]\ntitle = \"Steuer\"\ndue = \"2026-11-25\"\n[[world.tasks]]\ntitle = \"Altpapier\"\ndue = \"2026-11-18\"\ndone = true");
        let at = crate::eval::world::local_ms("2026-11-19T00:00", "Europe/Berlin").unwrap();
        s.tasks.push((iris_core::ExternalTask { title: "Vokabeln lernen".into(), due_at: Some(at), date_only: true, list_id: None, repeat: String::new() }, "Schule".into()));
        let open = answer(&mut s, "task.show", &json!({}));
        assert_eq!(open["tasks"], json!([{"title": "Steuer", "due": "2026-11-25", "done": false}, {"title": "Vokabeln lernen", "due": "2026-11-19", "done": false}]));
        let day = answer(&mut s, "task.show", &json!({"date": "2026-11-18"}));
        assert_eq!(day["tasks"], json!([{"title": "Altpapier", "due": "2026-11-18", "done": true}]));
        assert_eq!(answer(&mut s, "task.show", &json!({"date": "2026-11-18", "days": 2}))["tasks"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn the_overview_has_the_parts_that_are_set_up() {
        let world = |missing: &str| state(&format!("[world]\nmissing = {missing}\n{SCHOOL}[[world.events]]\ndate = \"2026-11-19\"\nstart = \"16:00\"\nend = \"17:00\"\ntitle = \"Zahnarzt\""));
        let tomorrow = json!({"tomorrow": true});
        let a = answer(&mut world("[\"weather\"]"), "day.overview", &tomorrow);
        assert_eq!((a["date"].as_str(), a["lessons"][0]["subject"].as_str(), a["events"][0]["title"].as_str()), (Some("2026-11-19"), Some("Mathe"), Some("Zahnarzt")));
        assert!(a.get("weather").is_none() && a.get("missing").is_none(), "what is not set up is not named: {a}");
        assert_eq!(a["tasks"], json!([]), "nothing due is an empty list");
        let a = answer(&mut world("[\"calendar_read\", \"school\"]"), "day.overview", &json!({}));
        assert_eq!(a, json!({"ok": true, "date": "2026-11-18", "alarm": null, "tasks": [], "missing": {"events": "denied", "weather": "unavailable"}}));
        let none = answer(&mut world("[\"weather\", \"school\", \"calendar_read\", \"tasks\"]"), "day.overview", &json!({}));
        assert_eq!(none, json!({"ok": false, "error": "unavailable"}));
        // what a case lets go wrong is named, one the phone cannot do at all is not
        let fixed = "[world.answers]\n\"school.timetable\" = { ok = false, error = \"failed\" }\n\"calendar.show\" = { ok = false, error = \"unavailable\" }\n\"task.show\" = { ok = false, error = \"denied\" }";
        let a = answer(&mut state(fixed), "day.overview", &json!({}));
        assert_eq!(a, json!({"ok": true, "date": "2026-11-18", "alarm": null, "missing": {"lessons": "failed", "tasks": "denied", "weather": "unavailable"}}));
    }

    #[test]
    fn memory_and_unknown_actions() {
        let mut s = state("[world]\nmemory = [\"Brötchen kaufe ich beim Bäcker Beispiel.\"]\n[world.answers]\n\"joke.tell\" = { ok = true, text = \"Ein Witz\" }");
        assert_eq!(answer(&mut s, "memory.recall", &json!({"about": "Brötchen"}))["facts"].as_array().unwrap().len(), 1);
        assert_eq!(answer(&mut s, "memory.recall", &json!({"about": "Auto"}))["facts"], json!([]));
        assert_eq!(answer(&mut s, "memory.remember", &json!({"fact": "Eier bei Netto"}))["ok"], true);
        assert_eq!(s.facts.len(), 2);
        assert_eq!(answer(&mut s, "joke.tell", &json!({}))["text"], "Ein Witz");
        let mut s = state("[world.answers]\n\"calendar.show\" = { ok = false, error = \"denied\" }");
        assert_eq!(answer(&mut s, "calendar.show", &json!({}))["error"], "denied", "what a case fixes goes before the world");
        assert_eq!(answer(&mut s, "lyrics.show", &json!({"song": "x"})), json!({"ok": false, "error": "unavailable"}));
    }
}
