//! Results that are too large for the model ([`crate::budget`]): what it reads, how it reads on, and that the app still
//! gets everything. Invented examples.

use super::*;
use crate::budget::{bytes, RESULT, RESULTS, SMALLEST_RESULT};
use crate::Privacy;

/// Answers each action with a fixed result.
struct Fixed(Vec<(&'static str, Value)>);

impl Executor for Fixed {
    fn now_ms(&self) -> i64 {
        NOW
    }
    fn execute(&self, action: &Checked, _: Option<&str>) -> Value {
        self.0.iter().find(|(id, _)| *id == action.id).map_or_else(|| json!({"ok": true}), |(_, r)| r.clone())
    }
    fn prepare(&self, action: Checked, ask: bool) -> Result<Prepared, Value> {
        match self.0.iter().find(|(id, r)| *id == action.id && r["ok"] == false) {
            Some((_, refused)) => Err(refused.clone()),
            None => Ok(Prepared { action, ask, consent: None }),
        }
    }
}

fn events(count: usize) -> Vec<Value> {
    (0..count).map(|n| json!({"date": format!("2026-12-{:02}", 1 + n / 10), "start": "10:00", "title": format!("Termin {n} mit Übung")})).collect()
}

fn show() -> (&'static str, Value) {
    ("calendar_show", json!({}))
}

fn more(id: &str) -> (&'static str, Value) {
    ("load_more", json!({ "id": id }))
}

/// Runs a turn in which the model makes these calls, one reply after the other, and then answers.
fn turn(replies: &[&[(&str, Value)]], executor: &dyn Executor) -> (Outcome, Vec<Value>) {
    let script = Script::new(replies.iter().map(|r| calls(r)).chain([text("Fertig.")]).collect());
    let (m, actions) = (model(), every());
    let outcome = new_agent(script.clone()).start(request("Was steht an?", &m, &actions), executor);
    (outcome, script.sent())
}

/// Every result in a request, oldest first. Each must be a JSON object.
fn results(request: &Value) -> Vec<Value> {
    let tools = request["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "tool");
    tools.map(|m| serde_json::from_str(m["content"].as_str().unwrap()).unwrap()).inspect(|r: &Value| assert!(r.is_object())).collect()
}

fn count(result: &Value, list: &str) -> usize {
    result[list].as_array().map_or(0, Vec::len)
}

#[test]
fn the_model_reads_a_long_list_in_parts_and_the_app_gets_it_whole() {
    let whole = json!({"ok": true, "events": events(200)});
    let (outcome, sent) = turn(&[&[show()], &[more("calendar_show_1")], &[more("calendar_show_1")]], &Fixed(vec![("calendar.show", whole.clone())]));
    let Outcome::Answer { done, .. } = outcome else { panic!("{outcome:?}") };
    assert_eq!(done.len(), 1, "reading on is no action");
    assert_eq!(done[0].result, whole);

    // the tool is there only once something was cut, and as long as there is a rest
    let offered: Vec<bool> = sent.iter().map(|r| names(r).contains(&"load_more".to_string())).collect();
    assert_eq!(offered, [false, true, true, false]);

    let read = results(&sent[3]);
    assert!(read.iter().all(|r| r["ok"] == true && r["events_total"] == 200 && r.to_string().len() <= bytes(RESULT)));
    assert_eq!(read[0]["load_more"], "calendar_show_1");
    assert!(read[2].get("load_more").is_none() && read[2].get("events_left_out").is_none());
    let titles: Vec<Value> = read.iter().flat_map(|r| r["events"].as_array().unwrap()).map(|e| e["title"].clone()).collect();
    assert_eq!(titles, whole["events"].as_array().unwrap().iter().map(|e| e["title"].clone()).collect::<Vec<_>>());
    // each part names the day of its first date, whichever part had it before
    assert!(read.iter().all(|r| r["events"][0]["day"].is_string()), "{read:?}");
}

#[test]
fn a_result_at_the_limit_is_untouched_and_a_byte_more_is_not() {
    let with = |len: usize| {
        let empty = json!({"ok": true, "text": ""}).to_string().len();
        json!({"ok": true, "text": "a".repeat(len - empty)})
    };
    for (len, whole) in [(bytes(RESULT), true), (bytes(RESULT) + 1, false)] {
        let result = with(len);
        let (_, sent) = turn(&[&[show()]], &Fixed(vec![("calendar.show", result.clone())]));
        let read = &results(&sent[1])[0];
        assert_eq!((*read == result, names(&sent[1]).contains(&"load_more".to_string())), (whole, !whole), "{len}");
    }
}

#[test]
fn eight_large_results_share_the_room_of_the_turn_and_none_is_an_empty_list() {
    let phone = Fixed(vec![("calendar.show", json!({"ok": true, "events": events(300)}))]);
    let (outcome, sent) = turn(&[&vec![show(); 8]], &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }), "{outcome:?}");
    let read = results(&sent[1]);
    let ids: Vec<String> = (1..=8).map(|n| format!("calendar_show_{n}")).collect();
    assert_eq!(read.iter().map(|r| r["load_more"].as_str().unwrap()).collect::<Vec<_>>(), ids);
    assert!(count(&read[0], "events") > 50 && count(&read[7], "events") < 10);
    for r in &read {
        assert_eq!(count(r, "events") as u64 + r["events_left_out"].as_u64().unwrap(), 300);
        assert!(r.get("events").is_none_or(|e| !e.as_array().unwrap().is_empty()), "{r}");
    }
    let all: usize = read.iter().map(|r| r.to_string().len()).sum();
    assert!(all <= bytes(RESULTS + 8 * SMALLEST_RESULT), "{all}");
}

#[test]
fn results_that_fit_whole_use_up_the_room_too() {
    let whole = json!({"ok": true, "events": events(70)});
    assert!((bytes(RESULT) * 3 / 4..bytes(RESULT)).contains(&whole.to_string().len()));
    let (_, sent) = turn(&[&vec![show(); 8]], &Fixed(vec![("calendar.show", whole)]));
    let cut: Vec<bool> = results(&sent[1]).iter().map(|r| r.get("load_more").is_some()).collect();
    assert!(!cut[0] && !cut[1] && cut[5..] == [true; 3], "{cut:?}");
}

#[test]
fn six_rounds_of_reading_on_end_with_no_room_and_never_with_limit() {
    let phone = Fixed(vec![("calendar.show", json!({"ok": true, "events": events(3_000)}))]);
    let on = [more("calendar_show_1")];
    let (outcome, sent) = turn(&[&[show()], &on, &on, &on, &on], &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }), "{outcome:?}");
    let read = results(&sent[5]);
    assert_eq!(read.len(), 5);
    assert!(read[..4].iter().all(|r| count(r, "events") > 50));
    assert_eq!(read[4], json!({"ok": false, "error": "no_room"}));
    assert!(names(&sent[5]).contains(&"load_more".to_string()), "its description says what no_room means");

    // as many calls as there can be, every one with a huge result
    let many = vec![show(); 8];
    let (outcome, _) = turn(&[&many, &many, &many, &many, &many], &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }), "{outcome:?}");
}

#[test]
fn a_small_result_gets_through_when_the_room_is_used_up() {
    let phone = Fixed(vec![("calendar.show", json!({"ok": true, "events": events(300)})), ("timer.set", json!({"ok": true, "seconds": 60}))]);
    let (_, sent) = turn(&[&vec![show(); 7], &[("timer_set", json!({"seconds": 60}))]], &phone);
    assert_eq!(results(&sent[2])[7], json!({"ok": true, "seconds": 60}));
}

#[test]
fn an_id_nobody_gave_and_a_call_without_one_are_refused() {
    let phone = Fixed(vec![("calendar.show", json!({"ok": true, "events": events(200)}))]);
    let (_, sent) = turn(&[&[more("calendar_show_1"), show(), more("calendar_show_2"), ("load_more", json!({}))]], &phone);
    let read = results(&sent[1]);
    let errors: Vec<&Value> = [&read[0], &read[2], &read[3]].map(|r| &r["error"]).to_vec();
    assert_eq!(errors, ["not_found", "not_found", "invalid"]);
}

#[test]
fn the_rest_is_gone_with_the_turn() {
    let phone = Fixed(vec![("calendar.show", json!({"ok": true, "events": events(200)}))]);
    let script = Script::new(vec![calls(&[show()]), text("Viel."), calls(&[more("calendar_show_1")]), text("Weg.")]);
    let (m, actions) = (model(), every());
    let mut agent = new_agent(script.clone());
    for sentence in ["Was steht an?", "Und danach?"] {
        assert!(matches!(agent.start(request(sentence, &m, &actions), &phone), Outcome::Answer { .. }));
    }
    let sent = script.sent();
    assert!(!names(&sent[2]).contains(&"load_more".to_string()));
    assert_eq!(results(&sent[3]), [json!({"ok": false, "error": "not_found"})]);
}

#[test]
fn many_choices_are_cut_like_any_list_and_one_not_shown_can_still_be_picked() {
    let choices: Vec<Value> = (0..200).map(|n| json!({"id": format!("k{n:03}"), "title": "Müll rausbringen", "at": "2026-11-20T09:00"})).collect();
    let phone = Fixed(vec![("reminder.delete", json!({"ok": false, "error": "ambiguous", "choices": choices}))]);
    let (_, sent) = turn(&[&[("reminder_delete", json!({"title": "Müll"}))]], &phone);
    let read = &results(&sent[1])[0];
    assert_eq!((&read["error"], &read["choices_total"], &read["load_more"]), (&json!("ambiguous"), &json!(200), &json!("reminder_delete_1")));

    let script = Script::new(vec![calls(&[("reminder_delete", json!({"title": "Müll", "id": "k199"}))])]);
    let (m, actions) = (model(), every());
    let outcome = new_agent(script).start(request("Die letzte", &m, &actions), &Phone::default());
    let Outcome::Confirm { question, .. } = outcome else { panic!("{outcome:?}") };
    assert_eq!(question.args["id"], "k199");
}

#[test]
fn the_rest_outlives_a_question_and_what_it_says_counts_as_read() {
    let phone = Fixed(vec![("calendar.show", json!({"ok": true, "events": events(200)}))]);
    let script = Script::new(vec![calls(&[show()]), calls(&[("note_remove", json!({"text": "Milch"}))]), calls(&[more("calendar_show_1")]), calls(&[("memory_remember", json!({"fact": "Mag Tee"}))])]);
    let (m, actions) = (model(), every());
    let mut agent = new_agent(script.clone());
    assert!(matches!(agent.start(request("Was steht an? Und lösch die Notiz mit Milch", &m, &actions), &phone), Outcome::Confirm { .. }));
    // after a result the model has read, keeping something needs a yes
    assert!(matches!(answer(&mut agent, true, &phone), Outcome::Confirm { .. }));
    assert!(count(&results(&script.sent()[3])[2], "events") > 50);
}

#[test]
fn what_a_loaded_module_brings_stays_whole() {
    let long: crate::guidance::Source = |id| (id == "weather").then(|| &*"Regel. ".repeat(1_500).leak());
    let script = Script::new(vec![calls(&[("load_module", json!({"modules": ["weather"]}))]), text("Gut.")]);
    let (m, actions) = (model(), every());
    let mut agent = new_agent(script.clone());
    agent.guidance = long;
    let _ = agent.start(request("Wetter?", &m, &actions), &Phone::default());
    assert_eq!(results(&script.sent()[1])[0]["guidance"]["weather"], long("weather").unwrap());
}

#[test]
fn the_rest_hides_names_as_its_beginning_did() {
    let privacy = Privacy { contacts: vec!["Anna Müller".into()], places: Vec::new() };
    let entries: Vec<Value> = (0..200).map(|n| json!({"title": format!("Anna Müller {n}"), "text": "Kommt sie heute noch?"})).collect();
    let phone = Fixed(vec![("calendar.show", json!({"ok": true, "events": entries})), ("notification.read", json!({"ok": true, "notifications": entries}))]);
    let script = Script::new(vec![calls(&[show(), ("notification_read", json!({}))]), calls(&[more("calendar_show_1"), more("notification_read_2")]), text("Gut.")]);
    let (m, actions) = (model(), every());
    let outcome = new_agent(script.clone()).start(Request { privacy: Some(&privacy), ..request("Was gibt es?", &m, &actions) }, &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }), "{outcome:?}");
    let sent = &script.sent()[2];
    let contents: Vec<&str> = sent["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "tool").map(|m| m["content"].as_str().unwrap()).collect();
    assert_eq!(contents.iter().map(|c| c.contains("Müller")).collect::<Vec<_>>(), [true, false, true, false]);
    assert!(contents[3].contains("[Kontakt 1]"));
}

/// The largest request there can be with real tools: results of nothing but quotation marks, each of which needs a
/// backslash, a full memory and a long conversation.
#[test]
fn not_even_the_largest_results_and_a_long_conversation_end_a_turn_with_limit() {
    let quotes = Fixed(vec![("calendar.show", json!({"ok": true, "text": "\" ".repeat(20_000)}))]);
    let many = vec![show(); 8];
    let script = Script::new([&many; 5].iter().map(|r| calls(r)).chain([text("Fertig.")]).collect());
    let memory = "trinkt gerne Tee. ".repeat(500);
    let history: Vec<Earlier> = (0..12).map(|n| serde_json::from_value(json!({"role": if n % 2 == 0 { "user" } else { "assistant" }, "content": "Wort ".repeat(600)})).unwrap()).collect();
    let (m, actions) = (model(), every());
    let request = Request { memory: &memory, history: &history, ..request("Was steht an?", &m, &actions) };
    let outcome = new_agent(script.clone()).start(request, &quotes);
    assert!(matches!(outcome, Outcome::Answer { .. }), "{outcome:?}");
    let largest = script.sent().iter().map(|r| r["messages"].to_string().len()).max().unwrap();
    assert!(largest > crate::provider::MAX_REQUEST_BYTES * 2 / 3, "{largest} is no large request");
}
