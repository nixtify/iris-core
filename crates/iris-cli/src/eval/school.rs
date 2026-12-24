//! What the eval phone answers about school, in the shapes of docs/AI_INTEGRATION.md ("What the phone returns"). It
//! filters as the app does, and it names what it could not read.

use super::answers::{sorted, span};
use super::case::{Homework, Lesson, World};
use jiff::civil::Date;
use serde_json::{json, Value};

/// The answer to one of the school's actions, or nothing when it is not one of them. `now` is the local time.
pub fn answer(w: &World, action: &str, args: &Value, today: Date, now: &str) -> Option<Value> {
    let from = args.get("date").and_then(Value::as_str).and_then(|d| d.parse().ok()).unwrap_or(today);
    let days = |default: i64| args.get("days").and_then(Value::as_i64).unwrap_or(default);
    let subject = args.get("subject").and_then(Value::as_str).map(str::to_lowercase);
    let asked = |name: &str| subject.as_ref().is_none_or(|x| name.to_lowercase().contains(x));
    let mut answer = match action {
        "school.timetable" => {
            let days: Vec<Value> = span(from, days(1)).map(|day| json!({"date": day.to_string(), "lessons": lessons(w, &day.to_string())})).collect();
            json!({"ok": true, "days": days})
        }
        "school.cancelled" => {
            let range: Vec<String> = span(from, days(5)).map(|d| d.to_string()).collect();
            let changes = w.lessons.iter().filter(|l| l.state != "regular" && range.contains(&l.date)).collect();
            json!({"ok": true, "changes": sorted(changes, begin)})
        }
        "school.next_lesson" => {
            let mut later: Vec<&Lesson> = w.lessons.iter().filter(|l| begin(l).as_str() >= now).collect();
            later.sort_by_key(|l| begin(l));
            let first = later.iter().position(|l| asked(&l.subject) || l.replaces.iter().any(|r| asked(&r.subject)));
            let lesson = first.map(|i| later[i]);
            let mut answer = json!({"ok": true, "lesson": lesson});
            if let (Some(i), Some(l)) = (first, lesson.filter(|l| l.state == "cancelled" || !asked(&l.subject))) {
                answer["then"] = json!(later[i..].iter().find(|x| begin(x) >= begin(l) && x.state != "cancelled" && asked(&x.subject)));
            }
            answer
        }
        "school.homework" => {
            let range: Vec<String> = span(today, days(7) + 1).map(|d| d.to_string()).collect();
            let due: Vec<&Homework> = w.homework.iter().filter(|h| h.due.as_ref().is_none_or(|d| range.contains(d)) && asked(&h.subject)).collect();
            // without a due date at the end, as the school's server lists them
            json!({"ok": true, "homework": sorted(due, |h| h.due.clone().unwrap_or_else(|| "9999".into()))})
        }
        "school.exams" => json!({"ok": false, "error": w.exams_unread.clone()?}),
        _ => return None,
    };
    if let Some(code) = w.exams_unread.as_ref().filter(|_| ["school.timetable", "school.cancelled", "school.next_lesson"].contains(&action)) {
        answer["missing"] = json!({"exams": code});
    }
    Some(answer)
}

/// The lessons of one day; the day stands beside them, not in each.
fn lessons(w: &World, day: &str) -> Value {
    let mut lessons = sorted(w.lessons.iter().filter(|l| l.date == day).collect(), begin);
    for lesson in lessons.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
        lesson.remove("date");
    }
    lessons
}

fn begin(l: &Lesson) -> String {
    format!("{}T{}", l.date, l.start)
}

#[cfg(test)]
mod tests {
    use crate::eval::answers::answer;
    use crate::eval::case::Case;
    use crate::eval::world::State;
    use serde_json::json;

    fn state(world: &str) -> State {
        State::new(Case::parse(&format!("[[turn]]\nsay = \"x\"\n{world}")).unwrap().world).unwrap()
    }

    const SCHOOL: &str = r#"
[[world.lessons]]
date = "2026-11-19"
start = "09:50"
end = "10:35"
subject = "Deutsch"
state = "cancelled"
info = "Frau Beispiel ist krank"
[[world.lessons]]
date = "2026-11-19"
start = "08:00"
end = "08:45"
subject = "Mathe"
[[world.lessons]]
date = "2026-11-20"
start = "08:00"
end = "08:45"
subject = "Englisch"
state = "irregular"
replaces = [{ subject = "Deutsch", state = "cancelled" }]
[[world.lessons]]
date = "2026-11-23"
start = "08:00"
end = "08:45"
subject = "Deutsch"
[[world.homework]]
due = "2026-11-19"
subject = "Mathe"
text = "Seite 12"
[[world.homework]]
due = "2026-11-27"
subject = "Englisch"
text = "Vokabeln"
[[world.homework]]
subject = "Kunst"
text = "Skizze"
"#;

    #[test]
    fn the_timetable_shows_every_day_asked_for_in_order() {
        let mut s = state(SCHOOL);
        let a = answer(&mut s, "school.timetable", &json!({"date": "2026-11-19", "days": 3}));
        let days = a["days"].as_array().unwrap();
        assert_eq!(days.len(), 3);
        assert_eq!(days[0]["lessons"][0], json!({"start": "08:00", "end": "08:45", "subject": "Mathe", "room": "", "teacher": "", "state": "regular"}));
        assert_eq!((days[0]["lessons"][1]["state"].as_str(), days[0]["lessons"][1]["info"].as_str()), (Some("cancelled"), Some("Frau Beispiel ist krank")));
        assert_eq!(days[1]["lessons"][0]["replaces"], json!([{"subject": "Deutsch", "state": "cancelled"}]));
        assert_eq!(days[2], json!({"date": "2026-11-21", "lessons": []}), "a free day is named, not left out");
        assert_eq!(answer(&mut s, "school.timetable", &json!({}))["days"], json!([{"date": "2026-11-18", "lessons": []}]));
        let changes = answer(&mut s, "school.cancelled", &json!({}));
        assert_eq!(changes["changes"].as_array().unwrap().len(), 2, "five days by default");
        assert_eq!(changes["changes"][0]["date"], "2026-11-19");
    }

    #[test]
    fn the_next_lesson_may_be_cancelled_and_then_names_the_one_that_takes_place() {
        let mut s = state(SCHOOL);
        let any = answer(&mut s, "school.next_lesson", &json!({}));
        assert_eq!((any["lesson"]["subject"].as_str(), any.get("then")), (Some("Mathe"), None));
        let german = answer(&mut s, "school.next_lesson", &json!({"subject": "deutsch"}));
        assert_eq!((german["lesson"]["state"].as_str(), german["then"]["date"].as_str()), (Some("cancelled"), Some("2026-11-23")));
        let mut s = state(&format!("[world]\nnow = \"2026-11-19T12:00\"\n{SCHOOL}"));
        let german = answer(&mut s, "school.next_lesson", &json!({"subject": "deutsch"}));
        assert_eq!((german["lesson"]["subject"].as_str(), german["then"]["date"].as_str()), (Some("Englisch"), Some("2026-11-23")), "another lesson is in its place");
        let mut s = state(&format!("[world]\nnow = \"2026-11-24T12:00\"\n{SCHOOL}"));
        assert_eq!(answer(&mut s, "school.next_lesson", &json!({})), json!({"ok": true, "lesson": null}));
    }

    #[test]
    fn exams_that_cannot_be_read_are_named() {
        let mut s = state(&format!("[world]\nexams_unread = \"failed\"\n{SCHOOL}"));
        for action in ["school.timetable", "school.cancelled", "school.next_lesson"] {
            assert_eq!(answer(&mut s, action, &json!({}))["missing"], json!({"exams": "failed"}), "{action}");
        }
        assert_eq!(answer(&mut s, "school.exams", &json!({})), json!({"ok": false, "error": "failed"}));
        assert!(answer(&mut s, "school.homework", &json!({})).get("missing").is_none());
    }

    #[test]
    fn homework_is_due_within_the_days_asked_for_or_without_a_day() {
        let mut s = state(SCHOOL);
        let mut titles = |args| answer(&mut s, "school.homework", &args)["homework"].as_array().unwrap().iter().map(|h| h["text"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(titles(json!({"days": 1})), ["Seite 12", "Skizze"]);
        assert_eq!(titles(json!({})), ["Seite 12", "Skizze"], "seven days by default");
        assert_eq!(titles(json!({"days": 9})), ["Seite 12", "Vokabeln", "Skizze"]);
        assert_eq!(titles(json!({"days": 14, "subject": "mathe"})), ["Seite 12"]);
        assert_eq!(answer(&mut s, "school.homework", &json!({"subject": "Kunst"}))["homework"], json!([{"due": null, "subject": "Kunst", "text": "Skizze", "done": false}]));
    }
}
