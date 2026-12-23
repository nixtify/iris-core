//! What the model reads about the dates in a result ([`crate::days`]): "today" is the turn's clock in the zone of the
//! request, and only the model's text carries the days.

use super::*;

/// Answers every call with the same result.
struct Fixed(Value);

impl Executor for Fixed {
    fn now_ms(&self) -> i64 {
        NOW
    }
    fn execute(&self, _: &Checked, _: Option<&str>) -> Value {
        self.0.clone()
    }
}

/// What the model reads and what the app gets when a lookup at `now` (local time with its zone) returns `result`.
fn read_at(now: &str, result: Value) -> (Value, Value) {
    let now: Zoned = now.parse().unwrap();
    let script = Script::new(vec![calls(&[("calendar_show", json!({}))]), text("Hier.")]);
    let (m, actions) = (model(), every());
    let request = Request { begun: Desk::default().begin(now.timestamp().as_millisecond()), zone: now.time_zone().iana_name().unwrap(), ..request("Was steht an?", &m, &actions) };
    let Outcome::Answer { done, .. } = new_agent(script.clone()).start(request, &Fixed(result)) else { panic!("no answer") };
    let read = script.sent()[1]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string();
    (serde_json::from_str(&read).unwrap(), done[0].result.clone())
}

/// The days the model reads for `dates`.
fn days_at(now: &str, dates: &[&str]) -> Vec<String> {
    let events: Vec<Value> = dates.iter().map(|d| json!({ "at": d })).collect();
    let (read, _) = read_at(now, json!({"ok": true, "events": events}));
    read["events"].as_array().unwrap().iter().map(|e| e["at_day"].as_str().unwrap().to_string()).collect()
}

#[test]
fn the_model_reads_the_day_and_the_app_gets_the_result_as_it_was() {
    let result = json!({"ok": true, "events": [{"date": "2026-11-20", "title": "Zahnarzt"}]});
    let (read, kept) = read_at("2026-11-19T14:00[Europe/Berlin]", result.clone());
    assert_eq!(read, json!({"ok": true, "events": [{"date": "2026-11-20", "day": "fri tomorrow", "title": "Zahnarzt"}]}));
    assert_eq!(kept, result);
}

#[test]
fn an_action_the_user_confirmed_is_read_the_same_way() {
    let script = Script::new(vec![calls(&[("reminder_delete", json!({"title": "Müll"}))]), text("Gelöscht.")]);
    let (m, actions) = (model(), every());
    let phone = Fixed(json!({"ok": true, "title": "Müll", "at": "2026-11-19T16:00"}));
    let mut agent = new_agent(script.clone());
    assert!(matches!(agent.start(request("Lösch die Erinnerung an den Müll", &m, &actions), &phone), Outcome::Confirm { .. }));
    assert!(matches!(answer(&mut agent, true, &phone), Outcome::Answer { .. }));
    let read = script.sent()[1]["messages"].as_array().unwrap().last().unwrap()["content"].clone();
    assert_eq!(read, r#"{"ok":true,"title":"Müll","at":"2026-11-19T16:00","at_day":"thu tomorrow"}"#);
}

#[test]
fn a_call_that_is_refused_names_the_days_too() {
    // the title fits nothing: the reminders there are come back, for a call that runs at once and for one the user confirms
    let there = json!({"ok": false, "error": "not_found", "reminders": [{"title": "Müll", "at": "2026-11-19T16:00"}, {"title": "Zahnarzt", "at": "2026-11-20T09:00"}]});
    let expected = json!({"ok": false, "error": "not_found", "reminders": [{"title": "Müll", "at": "2026-11-19T16:00", "at_day": "thu tomorrow"}, {"title": "Zahnarzt", "at": "2026-11-20T09:00", "at_day": "fri"}]});
    let phone = Fixed(there.clone());
    let (m, actions) = (model(), every());
    for (tool, args) in [("reminder_rename", json!({"title": "Muell", "new_title": "Papiermüll"})), ("reminder_delete", json!({"title": "Muell"}))] {
        let script = Script::new(vec![calls(&[(tool, args)]), text("Die finde ich nicht.")]);
        let mut agent = new_agent(script.clone());
        let mut outcome = agent.start(request("Die Erinnerung an den Müll", &m, &actions), &phone);
        if tool == "reminder_delete" {
            assert!(matches!(outcome, Outcome::Confirm { .. }), "{outcome:?}");
            outcome = answer(&mut agent, true, &phone);
        }
        let Outcome::Answer { done, .. } = outcome else { panic!("{tool}: {outcome:?}") };
        let read = script.sent()[1]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string();
        assert_eq!(serde_json::from_str::<Value>(&read).unwrap(), expected, "{tool}");
        assert_eq!(done[0].result, there, "{tool}");
    }
}

/// Finds nothing that fits when it looks up what the user is to be asked about, and names what there is.
struct NothingFits(Value);

impl Executor for NothingFits {
    fn now_ms(&self) -> i64 {
        NOW
    }
    fn execute(&self, action: &Checked, _: Option<&str>) -> Value {
        panic!("{} was carried out", action.id)
    }

    fn prepare(&self, _: Checked, _: bool) -> Result<Prepared, Value> {
        Err(self.0.clone())
    }
}

#[test]
fn a_call_refused_before_the_question_names_the_days_too() {
    let there = json!({"ok": false, "error": "not_found", "reminders": [{"title": "Müll", "at": "2026-11-19T16:00"}]});
    let script = Script::new(vec![calls(&[("reminder_delete", json!({"title": "Muell"}))]), text("Die finde ich nicht.")]);
    let (m, actions) = (model(), every());
    let outcome = new_agent(script.clone()).start(request("Lösch die Erinnerung an den Müll", &m, &actions), &NothingFits(there));
    assert!(matches!(outcome, Outcome::Answer { .. }), "nobody is asked: {outcome:?}");
    let read = script.sent()[1]["messages"].as_array().unwrap().last().unwrap()["content"].clone();
    assert_eq!(read, r#"{"ok":false,"error":"not_found","reminders":[{"title":"Müll","at":"2026-11-19T16:00","at_day":"thu tomorrow"}]}"#);
}

#[test]
fn today_is_the_users_date_not_that_of_utc() {
    // the same instant, 2026-11-18T11:30Z: already Thursday in Auckland; and 2026-11-19T04:00Z, still Wednesday in New York
    let dates = ["2026-11-18T20:00", "2026-11-19T20:00"];
    assert_eq!(days_at("2026-11-18T12:30[Europe/Berlin]", &dates), ["wed today", "thu tomorrow"]);
    assert_eq!(days_at("2026-11-19T00:30[Pacific/Auckland]", &dates), ["wed yesterday", "thu today"]);
    assert_eq!(days_at("2026-11-18T23:00[America/New_York]", &dates), ["wed today", "thu tomorrow"]);
}

#[test]
fn a_day_of_23_or_25_hours_is_one_day() {
    // the clocks go back on 2026-10-25 and forward on 2027-03-28; "tomorrow" is the next date, not the next 24 hours
    assert_eq!(days_at("2026-10-24T23:30[Europe/Berlin]", &["2026-10-25T23:45", "2026-10-26T00:15"]), ["sun tomorrow", "mon"]);
    assert_eq!(days_at("2026-10-25T00:15[Europe/Berlin]", &["2026-10-24T23:59", "2026-10-26T00:00"]), ["sat yesterday", "mon tomorrow"]);
    assert_eq!(days_at("2027-03-27T23:30[Europe/Berlin]", &["2027-03-28T03:00", "2027-03-29T00:00"]), ["sun tomorrow", "mon"]);
}
