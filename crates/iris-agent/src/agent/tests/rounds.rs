//! Several calls in one reply: which lookups may run together, the order of the results, how many calls run, and that
//! an error, a no or a dropped turn concerns exactly the calls it should. The sentences are invented examples.

use super::*;
use crate::provider::MAX_REPLY_CALLS;

/// Keeps which actions were handed over together: one entry per step, a lookup group or a single action.
#[derive(Default)]
pub(super) struct Steps {
    steps: Mutex<Vec<Vec<String>>>,
    /// Actions the user marked "ask first".
    ask: Vec<&'static str>,
    /// Actions that fail.
    broken: Vec<&'static str>,
}

impl Steps {
    fn answer(&self, action: &Checked) -> Value {
        if self.broken.contains(&action.id.as_str()) {
            return json!({"ok": false, "error": "unavailable"});
        }
        json!({"ok": true, "from": action.id})
    }
    fn taken(&self) -> Vec<Vec<String>> {
        self.steps.lock().unwrap().clone()
    }
}

impl Executor for Steps {
    fn now_ms(&self) -> i64 {
        NOW
    }
    fn execute(&self, action: &Checked, _: Option<&str>) -> Value {
        self.steps.lock().unwrap().push(vec![action.id.clone()]);
        self.answer(action)
    }
    fn execute_reads(&self, actions: &[Checked], events: &Events) -> Vec<Value> {
        self.steps.lock().unwrap().push(actions.iter().map(|a| a.id.clone()).collect());
        actions.iter().map(|a| events.step(&a.id, || self.answer(a))).collect()
    }
    fn prepare(&self, action: Checked, ask: bool) -> Result<Prepared, Value> {
        let ask = ask || self.ask.contains(&action.id.as_str());
        Ok(Prepared { action, ask, consent: None })
    }
}

/// The tool messages of a request, as (call id, result), after checking that they directly follow the reply that made
/// the calls and answer each of its calls once, in order.
fn results(request: &Value) -> Vec<(String, Value)> {
    let messages = request["messages"].as_array().unwrap();
    let reply = messages.iter().rposition(|m| m["role"] == "assistant").unwrap();
    let asked: Vec<&Value> = messages[reply]["tool_calls"].as_array().unwrap().iter().map(|c| &c["id"]).collect();
    let answered: Vec<&Value> = messages[reply + 1..].iter().map(|m| &m["tool_call_id"]).collect();
    assert_eq!(asked, answered, "every call has exactly one result, in the order of the calls");
    let result = |m: &Value| (m["tool_call_id"].as_str().unwrap().to_string(), serde_json::from_str(m["content"].as_str().unwrap()).unwrap());
    messages[reply + 1..].iter().map(result).collect()
}

fn timer(seconds: u32) -> (&'static str, Value) {
    ("timer_set", json!({"seconds": seconds}))
}

fn delete_note(text: &str) -> (&'static str, Value) {
    ("note_remove", json!({"text": text}))
}

fn timetable() -> (&'static str, Value) {
    ("school_timetable", json!({"date": "2026-11-19"}))
}

fn homework() -> (&'static str, Value) {
    ("school_homework", json!({"days": 1}))
}

fn weather() -> (&'static str, Value) {
    ("weather_show", json!({"date": "2026-11-19"}))
}

/// Runs one reply with `made` calls and then a text; returns the outcome and the requests sent.
fn one_round(made: &[(&str, Value)], executor: &dyn Executor) -> (Outcome, Vec<Value>) {
    let script = Script::new(vec![calls(made), text("Erledigt.")]);
    let (m, actions) = (model(), every());
    let outcome = new_agent(script.clone()).start(request("Mach das alles", &m, &actions), executor);
    (outcome, script.sent())
}

#[test]
fn lookups_next_to_each_other_run_together_and_an_action_separates_them() {
    let phone = Steps::default();
    let (outcome, sent) = one_round(&[timetable(), homework(), timer(60), weather()], &phone);
    assert_eq!(phone.taken(), [vec!["school.timetable", "school.homework"], vec!["timer.set"], vec!["weather.show"]]);
    let order = ["school.timetable", "school.homework", "timer.set", "weather.show"];
    let told: Vec<Value> = results(&sent[1]).into_iter().map(|(_, r)| r["from"].clone()).collect();
    assert_eq!(told, order);
    match outcome {
        Outcome::Answer { done, .. } => assert_eq!(done.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), order),
        other => panic!("{other:?}"),
    }
}

#[test]
fn everything_but_a_plain_lookup_of_the_phone_separates_a_group() {
    let load = ("load_module", json!({"modules": ["weather"]}));
    let refused = ("weather_show", json!({"date": "gestern"}));
    let of_the_core = ("note_show", json!({}));
    let of_the_phone = ("flashlight_set", json!({"on": true}));
    for (border, ran) in [(load, None), (refused, None), (of_the_core, Some("note.show")), (of_the_phone, Some("flashlight.set"))] {
        let phone = Steps::default();
        let likely = ["school".to_string()];
        let script = Script::new(vec![calls(&[timetable(), border.clone(), homework()]), text("Erledigt.")]);
        let (m, actions) = (model(), every());
        let outcome = new_agent(script.clone()).start(Request { likely: &likely, ..request("Mach das alles", &m, &actions) }, &phone);
        assert!(matches!(outcome, Outcome::Answer { .. }), "{outcome:?}");
        let steps: Vec<Vec<&str>> = [Some("school.timetable"), ran, Some("school.homework")].into_iter().flatten().map(|id| vec![id]).collect();
        assert_eq!(phone.taken(), steps, "{}", border.0);
        assert_eq!(results(&script.sent()[1]).len(), 3);
    }
}

#[test]
fn a_lookup_the_user_wants_to_be_asked_about_waits_and_is_in_no_group() {
    let phone = Steps { ask: vec!["school.homework"], ..Steps::default() };
    let script = Script::new(vec![calls(&[timetable(), homework(), weather()]), text("Erledigt.")]);
    let (m, actions) = (model(), every());
    let mut agent = new_agent(script);
    let outcome = agent.start(request("Stundenplan, Hausaufgaben und Wetter", &m, &actions), &phone);
    assert!(matches!(&outcome, Outcome::Confirm { question: Question { action: id, .. }, .. } if id == "school.homework"), "{outcome:?}");
    assert_eq!(phone.taken(), [vec!["school.timetable"]]);
    assert!(matches!(answer(&mut agent, true, &phone), Outcome::Answer { .. }));
    assert_eq!(phone.taken(), [vec!["school.timetable"], vec!["school.homework"], vec!["weather.show"]]);
}

/// `n` timers of different length, so that each call can be told apart.
fn timers(n: usize) -> Vec<(&'static str, Value)> {
    (1..=n).map(|i| timer(i as u32)).collect()
}

fn assert_only_the_first_eight_ran(outcome: &Outcome, request: &Value, made: usize) {
    let Outcome::Answer { done, .. } = outcome else { panic!("{outcome:?}") };
    assert_eq!(done.iter().map(|d| d.args["seconds"].as_u64().unwrap()).collect::<Vec<_>>(), (1..=8).collect::<Vec<_>>());
    let told = results(request);
    assert_eq!(told.len(), made);
    assert!(told[..8].iter().all(|(_, r)| r["ok"] == true));
    assert!(told[8..].iter().all(|(_, r)| *r == json!({"ok": false, "error": "too_many_calls"})), "{told:?}");
}

#[test]
fn of_too_many_calls_the_first_eight_run_and_the_model_can_make_the_rest_again() {
    let phone = Phone::default();
    for made in [9, MAX_REPLY_CALLS] {
        let (outcome, sent) = one_round(&timers(made), &phone);
        assert_only_the_first_eight_ran(&outcome, &sent[1], made);
    }
    let (outcome, _) = one_round(&timers(MAX_REPLY_CALLS + 1), &phone);
    assert_eq!(outcome, Outcome::Failed { error: "limit".into(), done: vec![] });
    // the count starts anew with every reply
    let script = Script::new(vec![calls(&timers(9)), calls(&[timer(9)]), text("Neun Timer laufen.")]);
    let (m, actions) = (model(), every());
    match new_agent(script).start(request("Stell neun Timer", &m, &actions), &phone) {
        Outcome::Answer { done, .. } => assert_eq!(done.len(), 9),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_streamed_reply_has_the_same_limits() {
    let streamed = |made: usize| {
        let pieces: Vec<Value> = timers(made).iter().enumerate().map(|(i, (name, args))| json!({"tool_calls": [{"index": i, "id": format!("c{i}"), "function": {"name": name, "arguments": args.to_string()}}]})).collect();
        Arc::new(Streamed { replies: Mutex::new(VecDeque::from([sse(&pieces), sse(&[json!({"content": "Erledigt."})])])), sent: Mutex::new(Vec::new()) })
    };
    let (m, actions) = (model(), every());
    let turn = |transport: Arc<Streamed>| heard_agent(transport).0.start(request("Stell viele Timer", &m, &actions), &Phone::default());
    let transport = streamed(9);
    let outcome = turn(transport.clone());
    assert_only_the_first_eight_ran(&outcome, &transport.sent.lock().unwrap()[1], 9);
}

#[test]
fn two_calls_with_the_same_id_get_their_own_results() {
    let twice = |(name, args): (&str, Value)| json!({"id": "same", "type": "function", "function": {"name": name, "arguments": args.to_string()}});
    let reply = json!({"choices": [{"finish_reason": "tool_calls", "message": {"content": null, "tool_calls": [twice(timetable()), twice(homework())]}}]});
    let script = Script::new(vec![reply, text("Erledigt.")]);
    let (m, actions) = (model(), every());
    let outcome = new_agent(script.clone()).start(request("Stundenplan und Hausaufgaben", &m, &actions), &Steps::default());
    assert!(matches!(outcome, Outcome::Answer { .. }));
    let told: Vec<(String, Value)> = results(&script.sent()[1]).into_iter().map(|(id, r)| (id, r["from"].clone())).collect();
    assert_eq!(told, [("same".to_string(), json!("school.timetable")), ("call_1".to_string(), json!("school.homework"))]);
}

#[test]
fn a_failed_call_does_not_stop_the_others() {
    let phone = Steps { broken: vec!["school.homework", "flashlight.set"], ..Steps::default() };
    let (outcome, sent) = one_round(&[timetable(), homework(), weather(), ("flashlight_set", json!({"on": true})), timer(60)], &phone);
    assert!(matches!(outcome, Outcome::Answer { .. }));
    let ok: Vec<Value> = results(&sent[1]).into_iter().map(|(_, r)| r["ok"].clone()).collect();
    assert_eq!(ok, [true, false, true, false, true]);
}

#[test]
fn a_no_in_the_middle_of_a_round_concerns_only_its_own_call() {
    // "Lösch die Notiz mit dem Rezept und stell einen Timer": no to the deletion, the timer runs all the same
    let phone = Steps::default();
    let script = Script::new(vec![calls(&[timetable(), delete_note("Rezept"), timer(600)]), text("Der Timer läuft, die Notiz ist noch da.")]);
    let (m, actions) = (model(), every());
    let mut agent = new_agent(script.clone());
    let outcome = agent.start(request("Lösch die Notiz mit dem Rezept und stell einen Timer", &m, &actions), &phone);
    assert!(matches!(&outcome, Outcome::Confirm { question: Question { action: id, .. }, .. } if id == "note.remove"), "{outcome:?}");
    assert_eq!(phone.taken(), [vec!["school.timetable"]], "what stands before is done, what stands behind waits");
    assert_eq!(script.sent().len(), 1, "the model is not asked before every call has its result");
    assert!(matches!(answer(&mut agent, false, &phone), Outcome::Answer { .. }));
    assert_eq!(phone.taken(), [vec!["school.timetable"], vec!["timer.set"]]);
    let told = results(&script.sent()[1]);
    assert_eq!(told[1].1, json!({"ok": false, "error": "declined"}));
    assert_eq!(told[2].1["ok"], true);
}

#[test]
fn a_yes_counts_for_one_call_only() {
    let phone = Phone::default();
    let script = Script::new(vec![calls(&[delete_note("Milch"), delete_note("Brot")]), text("Erledigt.")]);
    let (m, actions) = (model(), every());
    let mut agent = new_agent(script.clone());
    let asked = |outcome: Outcome| match outcome {
        Outcome::Confirm { question: Question { args, .. }, .. } => args["text"].as_str().unwrap().to_string(),
        other => panic!("{other:?}"),
    };
    assert_eq!(asked(agent.start(request("Lösch die Notizen mit Milch und Brot", &m, &actions), &phone)), "Milch");
    assert_eq!(asked(answer(&mut agent, true, &phone)), "Brot");
    assert_eq!(phone.ids(), ["note.remove"], "the second deletion waits for its own yes");
    assert!(waits(&agent));
    assert!(matches!(answer(&mut agent, true, &phone), Outcome::Answer { .. }));
    assert_eq!(phone.ids(), ["note.remove", "note.remove"]);
    assert_eq!(results(&script.sent()[1]).len(), 2);
}

#[test]
fn a_dismissed_question_carries_out_none_of_the_calls_that_waited() {
    let (m, actions) = (model(), every());
    let phone = Phone::default();
    let mut agent = new_agent(Script::new(vec![calls(&[delete_note("Milch"), timer(60)])]));
    assert!(matches!(agent.start(request("Lösch die Notiz mit Milch und stell einen Timer", &m, &actions), &phone), Outcome::Confirm { .. }));
    dismiss(&agent);
    assert!(matches!(answer(&mut agent, true, &phone), Outcome::Failed { .. }));
    assert!(phone.ids().is_empty(), "{:?}", phone.ids());
}
