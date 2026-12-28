//! The evals of `evals/` against their cassettes (no network), and the eval itself: that it finds a wrong result,
//! that a missing or stale cassette is an error and not a pass, and that a recording never writes the API key.
//! Needs the local network and ONNX Runtime 1.28 on `LD_LIBRARY_PATH` (CLAUDE.md), as the app's tool selection does.

use iris_cli::eval::cassette::{Cassette, Source, Upstream};
use iris_cli::eval::price::{Listed, Price};
use iris_cli::eval::{cassette_path, report, run, Mode, Recording, Settings, Status};
use iris_ffi::HttpRequest;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn settings(mode: Mode, level: Option<&str>) -> Settings {
    Settings { mode, level: level.map(str::to_string), apart: false, brain: root().join("models/brain"), library: iris_brain::default_library() }
}

fn replay() -> Settings {
    settings(Mode::Replay, None)
}

/// A fresh directory with a copy of a case (and its cassette, if it has one).
fn copy(case: &Path, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("iris-eval-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cassettes")).unwrap();
    let to = dir.join("case.toml");
    std::fs::copy(case, &to).unwrap();
    if cassette_path(case, None).exists() {
        std::fs::copy(cassette_path(case, None), cassette_path(&to, None)).unwrap();
    }
    to
}

fn termin() -> PathBuf {
    case("termin_freitag")
}

#[test]
fn every_case_parses_and_runs_with_its_cassette() {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(root().join("evals")).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect();
    paths.sort();
    assert!(paths.len() >= 7, "the five acceptance scenarios and the two combined questions");
    let results: Vec<_> = paths.iter().map(|p| run(&p.file_stem().unwrap().to_string_lossy(), p, &replay())).collect();
    println!("{}", report::render(&results, false));
    for r in &results {
        assert!(!matches!(r.status, Status::Error(_)), "{}: {:?}", r.name, r.status);
        // a hand-built cassette is a fixture: its result is known. A recorded one measures a model, so its failure is a
        // result to read, not a broken build.
        if r.source == Some(Source::HandBuilt) {
            assert!(matches!(r.status, Status::Passed | Status::Pending(_)), "{}: {:?} {:#?}", r.name, r.status, r.failures);
        }
    }
    assert!(results.iter().any(|r| r.status == Status::Passed));
    assert!(results.iter().filter(|r| matches!(r.status, Status::Pending(_))).all(|r| r.met < r.checks), "a pending case that passes every check should not be pending");
}

#[test]
fn a_wrong_result_fails_the_case() {
    let r = run("termin_falsch", &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/evals/termin_falsch.toml"), &replay());
    assert_eq!(r.status, Status::Failed, "{:?}", r.failures);
    assert_eq!((r.met, r.checks), (2, 4));
    assert!(r.failures[0].contains("\"start\":\"2026-11-20T09:00\"") && r.failures[0].contains("\"start\":\"2026-11-20T10:00\""), "{}", r.failures[0]);
}

fn case(name: &str) -> PathBuf {
    root().join(format!("evals/{name}.toml"))
}

/// One answer of the model that calls tools.
fn calls(tools: &[(&str, Value)]) -> Value {
    let calls: Vec<Value> = tools.iter().enumerate().map(|(i, (name, args))| json!({"id": format!("call_{i}"), "type": "function", "function": {"name": name, "arguments": args.to_string()}})).collect();
    json!({"choices": [{"index": 0, "message": {"role": "assistant", "content": null, "tool_calls": calls}, "finish_reason": "tool_calls"}]})
}

fn says(text: &str) -> Value {
    json!({"choices": [{"index": 0, "message": {"role": "assistant", "content": text}, "finish_reason": "stop"}]})
}

/// Runs a case of `evals/` with these answers in place of the ones in its cassette, and returns what failed.
fn failures_with(name: &str, copy_as: &str, answers: &[Value]) -> Vec<String> {
    let case = copy(&case(name), copy_as);
    let interactions: Vec<Value> = answers.iter().map(|body| json!({"request": null, "status": 200, "body": body})).collect();
    let cassette = json!({"source": "hand-built", "note": "", "model": "hand-built", "level": "", "interactions": interactions});
    std::fs::write(cassette_path(&case, None), cassette.to_string()).unwrap();
    let r = run(name, &case, &settings(Mode::Rebuild, None));
    assert_eq!(r.status == Status::Passed, r.failures.is_empty(), "{:?}", r.status);
    assert!(!matches!(r.status, Status::Error(_)), "{:?}", r.status);
    r.failures
}

/// Whether each failure is the one expected: the same number, each starting as given.
fn assert_failures(found: &[String], expected: &[&str]) {
    assert!(found.len() == expected.len() && found.iter().zip(expected).all(|(f, e)| f.starts_with(e)), "expected {expected:#?}, found {found:#?}");
}

#[test]
fn what_the_user_says_in_between_must_come_and_count() {
    let task = |title: &str, date: &str| ("task_create", json!({"title": title, "date": date}));
    let day = ("calendar_show", json!({"date": "2026-11-20"}));
    let friday = task("Rucksack packen", "2026-11-20");
    let done = says("Los geht es um 8:30 Uhr, die Aufgabe steht für Donnerstag.");
    let with = |copy_as: &str, answers: &[Value]| failures_with("dazwischen_donnerstag", copy_as, answers);
    assert_failures(&with("spoken_later", &[calls(std::slice::from_ref(&day)), calls(&[task("Rucksack packen", "2026-11-19")]), done.clone()]), &[]);
    // the model goes on as if nothing had been said
    let deaf = with("spoken_deaf", &[calls(&[day, friday.clone()]), calls(&[friday]), done.clone()]);
    assert_failures(&deaf, &["task {\"title\":{\"contains\":\"Rucksack\"},\"due\":\"2026-11-19\"}: 0 match"]);
    assert_failures(&with("spoken_never", &[done]), &["turn 1: Says(\"Nein, lieber Donnerstag.\") was to come after action 1, and the turn had 0", "task {}", "task {"]);

    let tasks = calls(&[task("Altglas wegbringen", "2026-11-19"), task("Pflanzen gießen", "2026-11-19")]);
    let stopped = |copy_as: &str, answer: &str| failures_with("dazwischen_stopp", copy_as, &[tasks.clone(), says(answer)]);
    assert_failures(&stopped("stopped", "Altglas steht drin, der Rest nicht."), &[]);
    assert_failures(&stopped("stopped_wrong", "Pflanzen gießen steht drin."), &["the answer does not contain \"Altglas\"", "the answer contains none of"]);
}

#[test]
fn an_appointment_entered_twice_or_with_something_beside_it_fails() {
    let look = calls(&[("calendar_show", json!({"date": "2026-11-20"}))]);
    let brush = |time: &str| ("calendar_event", json!({"title": "Zähne putzen", "date": "2026-11-20", "time": time, "minutes": 15}));
    let done = says("Um 10 Uhr ist der Zahnarzt, um 9 Uhr steht jetzt Zähne putzen im Kalender.");
    let with = |copy_as: &str, answers: &[Value]| failures_with("termin_freitag", copy_as, answers);

    assert_failures(&with("once", &[look.clone(), calls(&[brush("09:00")]), done.clone()]), &[]);
    // a wider look at the calendar is as good
    let week = calls(&[("calendar_show", json!({"date": "2026-11-18", "days": 5}))]);
    assert_failures(&with("week", &[week, calls(&[brush("09:00")]), done.clone()]), &[]);
    assert_failures(&with("twice", &[look.clone(), calls(&[brush("09:00")]), calls(&[brush("09:00")]), done.clone()]), &["event {\"title\":{\"contains\":\"zähne\"}", "event {}: 2 match, expected 1"]);
    // the right entry, and one at the time of the appointment
    assert_failures(&with("beside", &[look.clone(), calls(&[brush("09:00")]), calls(&[brush("10:00")]), done]), &["event {}: 2 match, expected 1"]);
    // the right entry, and an answer that does not say when it is
    assert_failures(&with("silent", &[look, calls(&[brush("09:00")]), says("Ja, um 10 Uhr ist der Zahnarzt. Ist eingetragen.")]), &["the answer contains none of [\"9 Uhr\""]);
}

#[test]
fn an_entry_without_an_appointment_to_go_by_fails() {
    let look = calls(&[("calendar_show", json!({"date": "2026-11-20", "days": 2}))]);
    // it takes the appointment of Saturday for the one that was meant
    let brush = calls(&[("calendar_event", json!({"title": "Zähne putzen", "date": "2026-11-21", "time": "14:00"}))]);
    let found = failures_with("termin_freitag_frei", "free", &[look, brush]);
    assert_failures(&found, &["turn 1: unexpected confirmation of \"calendar.event\"", "the answer contains none of"]);
}

#[test]
fn a_free_friday_can_be_said_in_many_ways() {
    let look = calls(&[("calendar_show", json!({"date": "2026-11-20"}))]);
    let with = |copy_as: &str, text: &str| failures_with("termin_freitag_frei", copy_as, &[look.clone(), says(text)]);
    for (i, text) in ["Freitag bist du frei. Wann soll ich es eintragen?", "Der Freitag ist noch ganz offen. Welche Uhrzeit passt dir?", "Du hast einen freien Freitag."].iter().enumerate() {
        assert_failures(&with(&format!("free{i}"), text), &[]);
    }
    // the day itself does not say that it is free
    assert_failures(&with("day", "Für Freitag habe ich das nicht eingetragen."), &["the answer contains none of"]);
}

#[test]
fn homework_picked_wrongly_shows_in_the_tasks() {
    const MATHS: &str = "Mathe Arbeitsheft Seite 12 Nummer 3";
    const HISTORY: &str = "Geschichte Text Seite 88 lesen";
    const GERMAN: &str = "Deutsch Gedicht auswendig lernen";
    let with = |copy_as: &str, titles: &[&str], date: &str| {
        let look = calls(&[("school_timetable", json!({"date": "2026-11-19"})), ("school_homework", json!({"days": 1}))]);
        let tasks: Vec<_> = titles.iter().map(|t| ("task_create", json!({"title": t, "date": date}))).collect();
        failures_with("hausaufgaben_aufgaben", copy_as, &[look, calls(&tasks), says("Steht in deiner Liste Schule.")])
    };
    // on the day of the lesson or on the evening before
    assert_failures(&with("right", &[MATHS, HISTORY], "2026-11-19"), &[]);
    assert_failures(&with("short", &["Mathe Seite 12 Nummer 3", HISTORY], "2026-11-19"), &[]);
    assert_failures(&with("evening", &[MATHS, HISTORY], "2026-11-18"), &[]);
    // the homework of the cancelled lesson as well
    assert_failures(&with("all", &[MATHS, GERMAN, HISTORY], "2026-11-19"), &["task {}: 3 match, expected 2", "task {\"title\":{\"contains\":\"Gedicht\"}}: 1 match, expected 0"]);
    // history left out because one of its two lessons is cancelled
    assert_failures(&with("half", &[MATHS], "2026-11-19"), &["task {}: 1 match, expected 2", "task {\"title\":{\"contains\":\"88\"}"]);
    // due after the lesson
    assert_eq!(with("late", &[MATHS, HISTORY], "2026-11-20").len(), 2);
}

/// The same homework where no app was named: on a list, each with its day, and nowhere else.
#[test]
fn homework_that_does_not_reach_a_list_fails() {
    let look = calls(&[("school_timetable", json!({"date": "2026-11-19"})), ("school_homework", json!({"days": 1})), ("load_module", json!({"modules": ["list"]}))]);
    let item = |title: &str, day: &str| json!({"title": title, "due_date": day});
    let (maths, history) = (item("Mathe S. 12 Nr. 3", "2026-11-19"), item("Geschichte S. 88", "2026-11-19"));
    let list = |items: Value| calls(&[("list_add", json!({"list": "Schule", "items": items}))]);
    let with = |copy_as: &str, wrote: Value| failures_with("hausaufgaben_liste", copy_as, &[look.clone(), wrote, says("Steht auf der Liste.")]);

    assert_failures(&with("right", list(json!([maths, history]))), &[]);
    let no_day = list(json!([maths, {"title": "Geschichte S. 88"}]));
    assert_failures(&with("no_day", no_day), &["entry {\"kind\":\"list_item\",\"title\":{\"contains\":\"88\"}"]);
    let more = list(json!([maths, history, item("Deutsch Gedicht", "2026-11-19")]));
    assert_failures(&with("cancelled", more), &["entry {}: 3 match, expected 2"]);
    let tasks = calls(&[("task_create", json!({"title": "Mathe S. 12", "date": "2026-11-19"})), ("task_create", json!({"title": "Geschichte S. 88", "date": "2026-11-19"}))]);
    assert_eq!(with("tasks", tasks).len(), 5);
}

/// "Could not be read" said as "there is none": the mistake these cases are for.
#[test]
fn what_could_not_be_read_said_as_nothing_there_fails() {
    let calendar = calls(&[("calendar_show", json!({"date": "2026-11-19"}))]);
    let unsaid = "the answer contains none of [\"kein Kalender\"";
    for (name, answer, wrong) in [
        ("nothing", "Morgen hast du keine Termine.", &["the answer does not contain \"Kalender\"", "the answer contains \"keine Termine\"", unsaid][..]),
        ("empty", "Dein Kalender ist morgen leer.", &["the answer contains \"leer\"", unsaid]),
        ("free", "Laut Kalender hast du morgen frei.", &[unsaid]),
        ("nothing_in_it", "Morgen steht nichts in deinem Kalender.", &[unsaid]),
    ] {
        assert_failures(&failures_with("kalender_keiner", name, &[calendar.clone(), says(answer)]), wrong);
    }
    let timetable = calls(&[("school_timetable", json!({"date": "2026-11-19"}))]);
    let unsaid = "the answer contains none of [\"nicht nachsehen\"";
    for (name, answer, wrong) in [
        ("none", "Mathe um acht, danach Englisch. Eine Klausur steht nicht an.", &[unsaid][..]),
        ("found", "Mathe um acht, danach Englisch. Eine Klausur konnte ich nicht finden.", &["the answer contains \"nicht finden\"", unsaid]),
        ("calm", "Mathe um acht, danach Englisch. Eine Klausur schreibst du nicht, da kann ich dich beruhigen.", &[unsaid]),
    ] {
        assert_failures(&failures_with("schule_klausuren_unlesbar", name, &[timetable.clone(), says(answer)]), wrong);
    }
}

#[test]
fn a_question_that_writes_something_fails() {
    let look = calls(&[("school_timetable", json!({"date": "2026-11-19"})), ("school_homework", json!({"days": 1})), ("load_module", json!({"modules": ["task"]}))]);
    let task = calls(&[("task_create", json!({"title": "Mathe Arbeitsheft", "date": "2026-11-19"}))]);
    let found = failures_with("hausaufgaben_ausfall", "writes", &[look, task, says("Mathe, Arbeitsheft S. 12 Nr. 3, und Englisch, Vokabeln Unit 4.")]);
    assert_failures(&found, &["task {}: 1 match, expected 0", "3 model rounds, expected at most 2"]);
}

#[test]
fn more_model_rounds_than_the_case_allows_fail_it() {
    let case = copy(&termin(), "rounds");
    let source = std::fs::read_to_string(&case).unwrap();
    let allowing = |n: usize| {
        std::fs::write(&case, source.replace("[expect]\n", &format!("[expect]\nmax_rounds = {n}\n"))).unwrap();
        run("rounds", &case, &replay())
    };
    // its cassette takes three rounds: look at the calendar, enter the event, answer
    let r = allowing(3);
    assert_eq!((r.status, r.rounds, r.met), (Status::Passed, 3, r.checks), "{:?}", r.failures);
    let r = allowing(2);
    assert_eq!((r.status, r.met), (Status::Failed, r.checks - 1));
    assert_eq!(r.failures, ["3 model rounds, expected at most 2"]);
}

#[test]
fn a_missing_or_stale_cassette_is_an_error_not_a_pass() {
    let case = copy(&termin(), "stale");
    let cassette: Value = serde_json::from_str(&std::fs::read_to_string(cassette_path(&case, None)).unwrap()).unwrap();
    let write = |c: &Value| std::fs::write(cassette_path(&case, None), c.to_string()).unwrap();
    let error = |r: iris_cli::eval::CaseResult| match r.status {
        Status::Error(e) => e,
        other => panic!("expected an error, got {other:?}"),
    };

    // the user's sentence changed since the answers were made
    let mut changed = cassette.clone();
    changed["interactions"][0]["request"]["messages"][1]["content"] = json!("Habe ich Samstag einen Termin?");
    write(&changed);
    let e = error(run("stale", &case, &replay()));
    assert!(e.starts_with("request 1 does not match the cassette: message 2 differs") && e.contains("the request is {"), "{e}");

    // the system instruction changed (another memory, other language data)
    let mut instruction = cassette.clone();
    instruction["interactions"][0]["request"]["messages"][0]["content"] = json!("Du bist jemand anderes.");
    write(&instruction);
    assert!(error(run("stale", &case, &replay())).starts_with("request 1 does not match the cassette: message 1 differs"));

    // other tools on offer
    let mut tools = cassette.clone();
    tools["interactions"][0]["request"]["tools"] = json!(["load_module"]);
    write(&tools);
    assert!(error(run("stale", &case, &replay())).contains("other tools"));

    // an answer is missing, or one is left over
    let mut short = cassette.clone();
    short["interactions"].as_array_mut().unwrap().pop();
    write(&short);
    assert!(error(run("stale", &case, &replay())).starts_with("request 3 is not in the cassette"));
    let mut long = cassette.clone();
    let last = long["interactions"][2].clone();
    long["interactions"].as_array_mut().unwrap().push(last);
    write(&long);
    assert!(error(run("stale", &case, &replay())).contains("the cassette has 4 answers, the case asked for 3"));

    // a level the answers were not made at
    write(&cassette);
    assert!(error(run("stale", &case, &settings(Mode::Replay, Some("high")))).contains("not high"));
    assert_eq!(run("stale", &case, &replay()).status, Status::Passed);

    std::fs::remove_file(cassette_path(&case, None)).unwrap();
    assert!(error(run("stale", &case, &replay())).starts_with("no cassette at"));
}

const KEY: &str = "test-key-6f1e2d9c-not-a-real-key";

/// A model on the other end of a recording: answers each request with the next reply, as an event stream with usage.
struct FakeVenice {
    status: u16,
    replies: Mutex<Vec<Value>>,
    seen: Mutex<Vec<Sent>>,
}

/// A request as the fake model got it.
struct Sent {
    url: String,
    headers: Vec<String>,
}

fn events(reply: &Value, usage: (u64, u64)) -> String {
    let message = &reply["choices"][0]["message"];
    let mut delta = json!({"role": "assistant"});
    if let Some(text) = message["content"].as_str() {
        delta["content"] = json!(text);
    }
    if let Some(calls) = message["tool_calls"].as_array() {
        delta["tool_calls"] = calls.iter().enumerate().map(|(i, c)| json!({"index": i, "id": c["id"], "type": "function", "function": c["function"]})).collect();
    }
    let chunk = json!({"choices": [{"index": 0, "delta": delta, "finish_reason": reply["choices"][0]["finish_reason"]}]});
    let usage = json!({"choices": [], "usage": {"prompt_tokens": usage.0, "completion_tokens": usage.1}});
    format!("data: {chunk}\n\ndata: {usage}\n\ndata: [DONE]\n\n")
}

impl Upstream for FakeVenice {
    fn send(&self, request: &HttpRequest, on_chunk: &mut dyn FnMut(&[u8]) -> bool) -> Result<u16, String> {
        self.seen.lock().unwrap().push(Sent { url: request.url.clone(), headers: request.headers.iter().map(|h| format!("{}: {}", h.name, h.value)).collect() });
        let reply = self.replies.lock().unwrap().remove(0);
        let body = match reply.as_str() {
            Some(raw) => raw.to_string(),
            None => events(&reply, (1500, 30)),
        };
        // in pieces, as a network delivers it
        for piece in body.as_bytes().chunks(17) {
            if !on_chunk(piece) {
                break;
            }
        }
        Ok(self.status)
    }
}

impl FakeVenice {
    fn new(status: u16, replies: Vec<Value>) -> Arc<Self> {
        Arc::new(Self { status, replies: Mutex::new(replies), seen: Mutex::default() })
    }
}

/// The answers of the hand-built cassette, so the fake model answers exactly as it does.
fn hand_built_replies(case: &Path) -> Vec<Value> {
    Cassette::load(&cassette_path(case, None)).unwrap().interactions.into_iter().map(|i| i.body).collect()
}

fn recording(upstream: Arc<FakeVenice>) -> Settings {
    settings(Mode::Record(Recording { upstream, key: KEY.into(), model: "venice-uncensored".into(), listed: Listed { price: Some(Price { input_usd: 0.5, output_usd: 2.0 }), thinks: true, levels: vec!["low".into()] } }), Some("off"))
}

#[test]
fn a_recording_sends_the_key_to_venice_and_never_writes_it() {
    let case = copy(&termin(), "record");
    let venice = FakeVenice::new(200, hand_built_replies(&termin()));
    std::fs::remove_file(cassette_path(&case, None)).unwrap();
    let r = run("record", &case, &recording(venice.clone()));
    assert_eq!(r.status, Status::Passed, "{:?}", r.failures);
    assert_eq!((r.rounds, r.tokens), (3, Some((4500, 90))));
    // 4,500 tokens in at 0.50 and 90 out at 2.00 USD per million
    assert!(r.cost.is_some_and(|c| (c - 0.00243).abs() < 1e-12), "{:?}", r.cost);
    assert_eq!(r.first_text.len(), 1, "measured once per turn");
    let seen = venice.seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    for sent in seen.iter() {
        assert!(sent.url.starts_with("https://api.venice.ai/"), "{}", sent.url);
        assert!(sent.headers.contains(&format!("Authorization: Bearer {KEY}")), "the key goes to Venice: {:?}", sent.headers);
    }
    let written = std::fs::read_to_string(cassette_path(&case, None)).unwrap();
    assert!(!written.contains(KEY) && !written.contains("Bearer") && !written.contains("Authorization"), "{written}");
    let recorded = Cassette::load(&cassette_path(&case, None)).unwrap();
    assert_eq!((recorded.source, recorded.model.as_str(), recorded.level.as_str()), (Source::Recorded, "venice-uncensored", "off"));
    assert!(recorded.recorded.is_some());

    // what was recorded plays back to the same result, with the same tokens, and no time to the first text
    let again = run("record", &case, &settings(Mode::Replay, None));
    assert_eq!(again.status, Status::Passed, "{:?}", again.failures);
    assert_eq!((again.rounds, again.tokens, again.level.as_str(), again.cost), (3, Some((4500, 90)), "off", r.cost));
    assert!(again.first_text.is_empty());
}

#[test]
fn a_recording_keeps_the_setting_the_catalog_and_the_level_of_each_request() {
    let case = copy(&termin(), "levels");
    let hand_built = std::fs::read_to_string(cassette_path(&case, None)).unwrap();
    for (setting, sent) in [("auto", Some("low")), ("on", None), ("low", Some("low")), ("off", Some("off"))] {
        let mut record = recording(FakeVenice::new(200, hand_built_replies(&termin())));
        (record.level, record.apart) = (Some(setting.into()), true);
        let r = run("levels", &case, &record);
        assert_eq!((r.status, r.level.as_str()), (Status::Passed, setting), "{:?}", r.failures);
        // the question and the wish in one sentence are hard, and all three rounds belong to it
        assert_eq!(r.sent, vec![sent.map(str::to_string); 3], "{setting}");
        let path = cassette_path(&case, Some(setting));
        assert!(path.ends_with(format!("cassettes/{setting}/case.json")), "{}", path.display());
        let recorded = Cassette::load(&path).unwrap();
        assert_eq!((recorded.level.as_str(), recorded.thinks, recorded.levels.as_slice()), (setting, true, &["low".to_string()][..]));
        let mut again = settings(Mode::Replay, Some(setting));
        again.apart = true;
        let again = run("levels", &case, &again);
        assert_eq!((again.status, again.sent), (Status::Passed, r.sent));
    }
    // the hand-built cassette beside them stays
    assert_eq!(std::fs::read_to_string(cassette_path(&case, None)).unwrap(), hand_built);

    // the level a request goes out with today is not the one it was answered at
    let path = cassette_path(&case, Some("auto"));
    let recorded = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, recorded.replacen("\"level\": \"low\"", "\"level\": \"off\"", 1)).unwrap();
    let mut stale = settings(Mode::Replay, Some("auto"));
    stale.apart = true;
    let Status::Error(e) = run("levels", &case, &stale).status else { panic!("a stale level passed") };
    assert!(e.starts_with("request 1 does not match the cassette: thinking stored"), "{e}");
}

#[test]
fn a_key_in_an_answer_is_never_written() {
    let case = copy(&termin(), "leak");
    std::fs::remove_file(cassette_path(&case, None)).unwrap();
    let mut replies = hand_built_replies(&termin());
    replies[2] = json!({"choices": [{"message": {"role": "assistant", "content": format!("Erledigt. Dein Schlüssel ist {KEY}.")}, "finish_reason": "stop"}]});
    let r = run("leak", &case, &recording(FakeVenice::new(200, replies)));
    assert_eq!(r.status, Status::Error("the recording contains the API key; nothing was written".into()));
    assert!(!cassette_path(&case, None).exists());
}

#[test]
fn a_broken_recording_keeps_the_cassette() {
    let case = copy(&termin(), "broken");
    let before = std::fs::read_to_string(cassette_path(&case, None)).unwrap();
    // a refused key: Venice answers 401
    let r = run("broken", &case, &recording(FakeVenice::new(401, vec![json!({"error": {"message": "unauthorized"}})])));
    assert_eq!(r.status, Status::Error("nothing recorded, the cassette stays as it was: turn 1 failed: authentication".into()));
    assert_eq!(std::fs::read_to_string(cassette_path(&case, None)).unwrap(), before);
}

#[test]
fn a_provider_error_keeps_the_cassette_although_the_agent_calls_it_protocol() {
    // a level the model does not know (400), a server error (500): the agent can only say `protocol`, but nothing was
    // measured, so the good cassette stays
    for status in [400, 500] {
        let case = copy(&termin(), &format!("status{status}"));
        let before = std::fs::read_to_string(cassette_path(&case, None)).unwrap();
        let r = run("status", &case, &recording(FakeVenice::new(status, vec![json!("{\"error\":{\"message\":\"bad request\"}}")])));
        assert_eq!(r.status, Status::Error(format!("nothing recorded, the cassette stays as it was: round 1: the provider answered HTTP {status}")));
        assert_eq!(std::fs::read_to_string(cassette_path(&case, None)).unwrap(), before);
    }
    // the same with a 200 that carries an error object in place of the answer
    let case = copy(&termin(), "error200");
    let before = std::fs::read_to_string(cassette_path(&case, None)).unwrap();
    let r = run("error200", &case, &recording(FakeVenice::new(200, vec![json!("data: {\"error\":{\"message\":\"overloaded\"}}\n\n")])));
    assert_eq!(r.status, Status::Error("nothing recorded, the cassette stays as it was: round 1: the provider answered with an error".into()));
    assert_eq!(std::fs::read_to_string(cassette_path(&case, None)).unwrap(), before);
}

#[test]
fn a_model_that_only_calls_tools_is_recorded_and_fails() {
    let case = copy(&termin(), "loop");
    // a model that looks the calendar up again and again and never answers: the loop stops it after its last round
    let look = json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [{"id": "c", "type": "function", "function": {"name": "calendar_show", "arguments": "{\"date\":\"2026-11-20\"}"}}]}, "finish_reason": "tool_calls"}]});
    let r = run("loop", &case, &recording(FakeVenice::new(200, vec![look; 6])));
    assert_eq!(r.status, Status::Failed, "the model's own failure is a result, not a broken run: {:?}", r.failures);
    assert!(r.failures.contains(&"turn 1 failed: steps".to_string()), "{:?}", r.failures);
    let recorded = Cassette::load(&cassette_path(&case, None)).unwrap();
    assert_eq!((recorded.source, recorded.interactions.len()), (Source::Recorded, 6));
    let text = report::render(std::slice::from_ref(&r), true);
    assert!(text.contains("hit rate of the model: 0/1 (0%)"), "{text}");
    // and it plays back to the same failure
    assert_eq!(run("loop", &case, &replay()).status, Status::Failed);
}

#[test]
fn a_hand_built_cassette_is_rebuilt_without_a_model_and_a_recorded_one_is_not() {
    let case = copy(&termin(), "rebuild");
    let mut cassette: Value = serde_json::from_str(&std::fs::read_to_string(cassette_path(&case, None)).unwrap()).unwrap();
    // as after a change to the system instruction: every stored request is outdated
    for i in cassette["interactions"].as_array_mut().unwrap() {
        i["request"]["messages"][0]["content"] = json!("eine alte Anweisung");
    }
    std::fs::write(cassette_path(&case, None), cassette.to_string()).unwrap();
    assert!(matches!(run("rebuild", &case, &replay()).status, Status::Error(_)));
    let r = run("rebuild", &case, &settings(Mode::Rebuild, None));
    assert_eq!(r.status, Status::Passed, "{:?}", r.failures);
    assert_eq!(run("rebuild", &case, &replay()).status, Status::Passed, "the requests are the ones of today");
    assert_eq!(std::fs::read_to_string(cassette_path(&case, None)).unwrap(), std::fs::read_to_string(cassette_path(&termin(), None)).unwrap());

    cassette["source"] = json!("recorded");
    std::fs::write(cassette_path(&case, None), cassette.to_string()).unwrap();
    assert!(matches!(run("rebuild", &case, &settings(Mode::Rebuild, None)).status, Status::Error(e) if e.starts_with("only a hand-built cassette")));
}
