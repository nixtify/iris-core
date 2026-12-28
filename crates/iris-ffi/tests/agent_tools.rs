//! The example sentences of every module (`modules/<id>/specs.toml`, and `specs/agent_no_tool.toml` for answers
//! without a tool): for every tool of the agent, what a user says and the call a model is expected to make. The fake model makes exactly these calls; the test checks that each passes the
//! registry, reaches its executor with the checked values (a core skill or the engine here, the phone through
//! `Phone::call`), waits for the user's yes where it must, and that every tool has an example. Whether a real model
//! chooses the same call can only be checked with that model.

mod common;

use common::*;
use iris_core::actions::registry;
use iris_core::tool::{name_of, tool, Risk};
use iris_core::{Entry, EntryKind};
use iris_ffi::Workspace;
use iris_store::lists::{self, contents, item, list, section, Content, Target};
use iris_store::notes::{self, folder, note, Extent, Sort};
use iris_store::short::Ids;
use iris_store::tags::{self, Owner};
use iris_store::workspace::{Origin, Slot, Table};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use tempfile::TempDir;

#[derive(Deserialize)]
struct Spec {
    #[serde(default)]
    case: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    text: String,
    #[serde(default = "de")]
    lang: String,
    calls: Vec<Call>,
}

#[derive(Deserialize)]
struct Call {
    tool: String,
    args: toml::Table,
}

fn de() -> String {
    "de".into()
}

/// The notes, folders, tags and lists that the examples speak of, in a directory of their own, which a draft needs.
fn workspace() -> (Arc<Workspace>, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::over(iris_store::Workspace::open(dir.path()).unwrap().with_clock(|| NOW));
    let store = ws.store();
    let user = store.begin_step(Origin::User, None, "").unwrap();
    let made = store.try_edit(&user, |e| {
        let inbox = notes::inbox(e, "Eingang")?;
        let lamp = note::create(e, Some(&inbox), "Fahrradlampe", "Kostet 20 Euro.")?;
        let tour = note::create(e, Some(&inbox), "Radtour", "- [ ] Karte\n- [ ] Brote")?;
        note::reorder(e, &lamp, Slot::First)?;
        let school = folder::create(e, None, "Schule", Sort::default())?;
        folder::create(e, Some(&school), "Mathe", Sort::default())?;
        folder::create(e, None, "Geschenke", Sort::default())?;
        for (note, tag) in [(&tour, "draußen"), (&tour, "Lad"), (&lamp, "Laden")] {
            tags::add(e, Owner::Note, note, tag)?;
        }
        tags::create(e, "alt", "")?;
        let shopping = list::create(e, "Einkauf", "", lists::Sort::default())?;
        for name in ["Getränke", "Drogerie"] {
            section::create(e, &shopping, name)?;
        }
        let hardware = list::create(e, "Baumarkt", "", lists::Sort::default())?;
        for (list, title) in [(&shopping, "Milch"), (&shopping, "Brot"), (&hardware, "Schrauben")] {
            item::create(e, Target::AboveSections(list), &Content { title: title.into(), ..Content::default() })?;
        }
        Ok(())
    });
    made.unwrap();
    store.end_step(&user).unwrap();
    (ws, dir)
}

/// Everything in it that a person sees, in a form to compare.
fn seen(ws: &Workspace) -> String {
    let seen = ws.store().try_read(|r| {
        let notes: Vec<_> = notes::all(r)?.into_iter().map(|(n, text)| (n.title, text, n.folder_id, n.pinned, n.tags)).collect();
        let tree = notes::tree(r, None, Sort::default(), Extent { depth: 9, lines: 999, skip: 0 })?;
        let lists = list::all(r)?;
        let items = lists.iter().map(|list| contents(r, &list.id, &jiff::tz::TimeZone::UTC, None)).collect::<iris_store::refusal::Result<Vec<_>>>()?;
        Ok(format!("{notes:?} {tree:?} {:?} {lists:?} {items:?}", tags::all(r)?))
    });
    seen.unwrap()
}

/// `args` with the short id of a note or an item in the place of `<its title>`.
fn with_ids(ws: &Workspace, args: Value) -> Value {
    let id = |title: &str| {
        let short = ws.store().try_read(|r| {
            if let Some((note, _)) = notes::all(r)?.into_iter().find(|(n, _)| n.title == title) {
                return Ok(Ids::of(r, Table::Note)?.short(&note.id).to_string());
            }
            let item = lists::hits(r, title)?.first.into_iter().find(|hit| hit.row.content.title == title).unwrap_or_else(|| panic!("nothing is called {title}"));
            Ok(Ids::of(r, Table::Task)?.short(&item.row.id).to_string())
        });
        json!(short.unwrap())
    };
    let title = |v: &Value| v.as_str().and_then(|s| s.strip_prefix('<')?.strip_suffix('>').map(str::to_string));
    let named = |v: Value| title(&v).map_or(v, |t| id(&t));
    let Value::Object(args) = args else { panic!("arguments are an object") };
    let each = |v| if let Value::Array(all) = v { all.into_iter().map(named).collect() } else { named(v) };
    args.into_iter().map(|(name, v)| (name, each(v))).collect()
}

/// Every module's `specs.toml`, found on disk like the modules themselves, and the sentences without a tool.
fn spec() -> Vec<Case> {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut files: Vec<_> = std::fs::read_dir(root.join("modules")).unwrap().map(|e| e.unwrap().path().join("specs.toml")).filter(|p| p.is_file()).collect();
    files.sort();
    files.push(root.join("specs/agent_no_tool.toml"));
    files
        .iter()
        .flat_map(|f| {
            let text = std::fs::read_to_string(f).unwrap();
            toml::from_str::<Spec>(&text).unwrap_or_else(|e| panic!("{}: {}", f.display(), e.message())).case
        })
        .collect()
}

fn request(text: &str, lang: &str) -> String {
    json!({
        "text": text,
        "lang": lang,
        "online": true,
        "settings": {"mode": "only_ai", "model": {"provider": {"kind": "open_router"}, "model": "std"}, "thinking": "off"},
        "options": {"deny_data_collection": true},
    })
    .to_string()
}

#[test]
fn every_example_call_reaches_its_executor_and_waits_for_a_yes_where_it_must() {
    for case in spec() {
        let (ws, _dir) = workspace();
        let wanted: Vec<(String, Value)> = case.calls.iter().map(|c| (c.tool.clone(), with_ids(&ws, serde_json::to_value(&c.args).unwrap()))).collect();
        let pairs: Vec<(&str, Value)> = wanted.iter().map(|(t, a)| (t.as_str(), a.clone())).collect();
        let mut answers = Vec::new();
        if !pairs.is_empty() {
            answers.push((200, calls(&pairs)));
        }
        answers.push((200, text("Erledigt.")));
        let (core, fake) = setup_with(answers, true);
        core.set_workspace(ws);
        core.show_drafts("de".into());
        // what the examples delete is there: nobody is asked about a reminder or an alarm that does not exist
        let mut dentist = Entry::new("r1".into(), EntryKind::Reminder, "Zahnarzt", NOW, "Europe/Berlin");
        dentist.due_at = Some(NOW + 86_400_000);
        fake.0.lock().unwrap().entries = vec![serde_json::to_value(dentist).unwrap()];
        fake.0.lock().unwrap().next_alarm = Some(NOW + 17 * 3_600_000);
        let mut r: Value = serde_json::from_str(&core.agent_turn(request(&case.text, &case.lang))).unwrap();
        let mut phone_calls = Vec::new();
        for (name, args) in &wanted {
            let action = registry().by_name(name).unwrap_or_else(|| panic!("{}: no tool {name}", case.text));
            let offered = tool(action, &case.lang).unwrap_or_else(|| panic!("{}: {name} has no description", case.text));
            // the favorite the fake phone marks "ask first" waits like any action that needs a yes
            // what is shown as a draft is asked about as a whole, after the turn (tests/agent_drafts.rs)
            let waits = offered.confirm && !action.preview || action.id == "favorite.run";
            if waits {
                assert_eq!((r["kind"].as_str(), r["action"].as_str()), (Some("confirm"), Some(action.id.as_str())), "{}: {r}", case.text);
                // the phone has only the calls before this one: this one waits for the yes
                assert_eq!(fake.0.lock().unwrap().calls.len(), phone_calls.len(), "{}: nothing before the yes", case.text);
                r = answer(&core, true);
            }
            if action.exec == "host" {
                phone_calls.push((action.id.clone(), args.clone()));
            }
        }
        assert_eq!(r["kind"], "answer", "{}: {r}", case.text);
        let w = fake.0.lock().unwrap();
        // the phone got exactly its own actions, with the checked values; nothing of the core's. Lookups next to each
        // other run at the same time, so they reach the phone in any order; `done` below has the order of the calls
        let sorted = |mut calls: Vec<(String, Value)>| {
            calls.sort_by_key(|(id, args)| format!("{id} {args}"));
            calls
        };
        let got = sorted(w.calls.clone());
        let expected = sorted(phone_calls.iter().map(|(id, args)| (id.clone(), normalised(id, args))).collect());
        assert_eq!(got, expected, "{}", case.text);
        // every call was carried out once, in order, and none was refused by the registry or left unhandled
        let done: Vec<&str> = r["done"].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap()).collect();
        let ids: Vec<String> = wanted.iter().map(|(t, _)| registry().by_name(t).unwrap().id.clone()).collect();
        assert_eq!(done, ids.iter().map(String::as_str).collect::<Vec<_>>(), "{}: {r}", case.text);
        for d in r["done"].as_array().unwrap() {
            assert_ne!(d["result"]["error"], "unavailable", "{}: {} is unknown to its executor", case.text, d["id"]);
            // the core's own actions give the model data, never a sentence to repeat
            let exec = registry().get(d["id"].as_str().unwrap()).unwrap().exec.as_str();
            if matches!(exec, "skill:lists" | "skill:notes" | "skill:tags") {
                assert_eq!(d["result"]["ok"], true, "{}: {d}", case.text);
            }
            // the text of a note is data
            let has_a_text = d["id"] == "note.read" || d["id"] == "note.delete";
            if exec != "host" && !has_a_text {
                assert!(d["result"]["text"].is_null() && d["result"]["question"].is_null(), "{}: {d}", case.text);
            }
        }
        // no tool call: the model answers itself and nothing is carried out
        if wanted.is_empty() {
            assert!(w.calls.is_empty() && done.is_empty(), "{}", case.text);
        }
    }
}

/// "Undo" means the last request, whatever it was: what came before is as the last request found it, for every action
/// that changes something. An action that cannot be taken back says so (docs/AI_INTEGRATION.md, "Undo").
#[test]
fn undo_after_any_action_never_takes_back_what_came_before_it() {
    let mut cannot = std::collections::BTreeSet::new();
    let mut tried = std::collections::BTreeSet::new();
    for case in spec() {
        for call in &case.calls {
            let action = registry().by_name(&call.tool).unwrap();
            if action.risk == Risk::Read || action.id == "entry.undo" {
                continue;
            }
            let (core, fake) = setup_with(Vec::new(), true);
            let (ws, _dir) = workspace();
            core.set_workspace(ws.clone());
            core.show_drafts("de".into());
            let mut dentist = Entry::new("r1".into(), EntryKind::Reminder, "Zahnarzt", NOW, "Europe/Berlin");
            dentist.due_at = Some(NOW + 86_400_000);
            fake.0.lock().unwrap().entries = vec![serde_json::to_value(dentist).unwrap()];
            fake.0.lock().unwrap().next_alarm = Some(NOW + 17 * 3_600_000);
            let ask = |tool: &str, args: Value| {
                fake.replies(vec![calls(&[(tool, args)]), text("Gut."), text("Gut.")]);
                let r = say(&core, "Bitte", &[]);
                if r["kind"] == "confirm" || !r["open"].as_array().unwrap().is_empty() { yes(&core) } else { r }
            };
            // what the examples change is there, each from a request of its own
            ask("timer_set", json!({"seconds": 600, "label": "pasta"}));
            match action.id.as_str() {
                "timer.resume" => drop(ask("timer_pause", json!({}))),
                "timer.skip" => drop(ask("timer_sequence", json!({"label": "workout", "steps": [{"seconds": 60}, {"seconds": 60}]}))),
                "stopwatch.stop" | "stopwatch.reset" => drop(ask("stopwatch_start", json!({}))),
                _ => {}
            }
            ask("reminder_create", json!({"title": "Oma", "date": "2026-11-19", "time": "16:00"}));
            ask("note_create", json!({"title": "Zahnarzt fragen"}));
            ask("list_add", json!({"list": "Garten", "items": [{"title": "Rosen schneiden"}]}));
            let there = |fake: &Fake| {
                let mut entries = fake.0.lock().unwrap().entries.clone();
                entries.sort_by_key(|e| e["id"].to_string());
                (entries, seen(&ws))
            };
            let before = there(&fake);
            let r = ask(&call.tool, with_ids(&ws, serde_json::to_value(&call.args).unwrap()));
            if r["done"][0]["result"]["ok"] != true {
                continue;
            }
            // only entries, and none of them is different: like a question, it did nothing that could be meant
            if there(&fake) == before && matches!(action.exec.as_str(), "skill:lists" | "skill:notes" | "skill:tags" | "skill:timer") {
                continue;
            }
            tried.insert(action.id.clone());
            let undone = ask("entry_undo", json!({}))["done"][0]["result"].clone();
            assert_eq!(there(&fake), before, "{}: {undone}", action.id);
            if undone["error"] == "cannot_undo" {
                assert_eq!(undone["not_undone"][0]["did"], json!(action.id), "{undone}");
                cannot.insert(action.id.clone());
            } else {
                assert_eq!(undone["ok"], true, "{}: {undone}", action.id);
            }
        }
    }
    let changing = registry().all().iter().filter(|a| a.risk != Risk::Read && a.id != "entry.undo").map(|a| a.id.clone());
    assert_eq!(tried, changing.collect(), "an example of each action does something here");
    // spot checks: with a way back or without
    assert!(["alarm.set", "call.start", "music.control", "notification.reply", "task.create"].iter().all(|id| cannot.contains(*id)), "{cannot:?}");
    assert!(cannot.iter().all(|id| !["list.", "note.", "tag.", "timer.", "reminder."].iter().any(|own| id.starts_with(own))), "{cannot:?}");
}

/// The values the registry passes on: weekdays in order, a message with single spaces.
fn normalised(id: &str, args: &Value) -> Value {
    let mut object = args.as_object().unwrap().clone();
    object.insert("type".into(), json!(id));
    let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
    let now = jiff::Timestamp::from_millisecond(NOW).unwrap().in_tz("Europe/Berlin").unwrap();
    Value::Object(registry().check(&Value::Object(object), &all, &now).expect("valid").args)
}

#[test]
fn every_tool_has_an_example_sentence_in_both_languages_of_its_description() {
    let cases = spec();
    for action in registry().all() {
        let name = name_of(&action.id);
        assert!(cases.iter().any(|c| c.calls.iter().any(|call| call.tool == name)), "no example sentence calls {name}");
        for lang in ["de", "en"] {
            assert!(tool(action, lang).is_some(), "{name} has no {lang} description");
        }
    }
    assert!(cases.iter().any(|c| c.lang == "en") && cases.iter().any(|c| c.lang == "de"));
}

/// The overview has the parts that are there, so it does not wait for the weather; with no part at all (`day`) it is gone.
#[test]
fn the_overview_of_the_day_does_not_need_the_weather() {
    let turn_without = |missing: &[&'static str]| {
        let load = calls(&[("load_module", json!({"modules": ["day"]}))]);
        let (core, fake) = setup_with(vec![(200, load), (200, calls(&[("day_overview", json!({"tomorrow": true}))])), (200, text("Morgen hast du Mathe."))], true);
        fake.0.lock().unwrap().missing = missing.to_vec();
        turn(&core, "Was steht morgen an?");
        let world = fake.0.lock().unwrap();
        let loaded: Value = serde_json::from_str(world.requests[1]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap()).unwrap();
        (loaded, world.calls.clone())
    };
    let (loaded, called) = turn_without(&["weather"]);
    assert_eq!(loaded["tools"], json!(["day_overview"]));
    assert_eq!(called, vec![("day.overview".to_string(), json!({"tomorrow": true}))]);
    let (loaded, called) = turn_without(&["day", "weather", "school", "calendar_read", "tasks"]);
    assert_eq!(loaded["ok"], false, "{loaded}");
    assert!(called.is_empty(), "neither offered nor accepted: {called:?}");
}
