//! A larger change of the notes is asked about as a whole, when the turn that made it ends. Until the yes nothing of it
//! counts, whichever way the turn or the app ends. Invented examples.

mod common;

use common::*;
use iris_ffi::{IrisCore, Workspace};
use iris_store::notes::{self, folder, note, Sort};
use iris_store::short::Ids;
use iris_store::workspace::{DraftState, Origin, Table};
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use tempfile::TempDir;

struct Studio {
    core: Arc<IrisCore>,
    fake: Fake,
    ws: Arc<Workspace>,
    dir: TempDir,
}

fn open_in(dir: &TempDir, core: &IrisCore) -> Arc<Workspace> {
    let ws = Workspace::over(iris_store::Workspace::open(dir.path()).unwrap().with_clock(|| NOW));
    core.set_workspace(ws.clone());
    core.show_drafts("de".into());
    ws
}

/// The notes "A" to "F" in "Alt", and the empty folder "Neu".
fn studio() -> Studio {
    let dir = tempfile::tempdir().unwrap();
    let (core, fake) = setup_with(Vec::new(), true);
    let ws = open_in(&dir, &core);
    let s = Studio { core, fake, ws, dir };
    s.by_hand(|e| {
        let old = folder::create(e, None, "Alt", Sort::default())?;
        folder::create(e, None, "Neu", Sort::default())?;
        ["A", "B", "C", "D", "E", "F"].iter().try_for_each(|title| note::create(e, Some(&old), title, &format!("Das ist {title}.")).map(drop))
    });
    s
}

impl Studio {
    fn by_hand(&self, f: impl FnOnce(&mut iris_store::workspace::Edit) -> iris_store::refusal::Result<()>) {
        let store = self.ws.store();
        let step = store.begin_step(Origin::User, None, "").unwrap();
        store.try_edit(&step, f).unwrap();
        store.end_step(&step).unwrap();
    }

    fn id(&self, title: &str) -> String {
        let id = |r: &iris_store::workspace::Reader| {
            let note = notes::all(r)?.into_iter().find(|(n, _)| n.title == title).expect("the note is there").0;
            Ok(Ids::of(r, Table::Note)?.short(&note.id).to_string())
        };
        self.ws.store().try_read(id).unwrap()
    }

    /// The titles in the folder, as the user finds them in the app.
    fn notes_in(&self, name: &str) -> Vec<String> {
        let found = self.ws.store().try_read(|r| {
            let id = folder::resolve(r, name)?;
            Ok(notes::all(r)?.into_iter().filter(|(n, _)| n.folder_id.as_deref() == Some(&id)).map(|(n, _)| n.title).collect::<Vec<_>>())
        });
        let mut titles = found.unwrap();
        titles.sort();
        titles
    }

    fn moves(&self, titles: &[&str]) -> Value {
        let ids: Vec<Value> = titles.iter().map(|title| json!({"id": self.id(title), "folder": "Neu"})).collect();
        calls(&ids.into_iter().map(|args| ("note_move", args)).collect::<Vec<_>>())
    }

    /// Moves the first four notes, which is more than Iris does without asking.
    fn rebuilt(&self) -> Value {
        self.fake.replies(vec![self.moves(&["A", "B", "C", "D"]), text("Passt das so?")]);
        say(&self.core, "Räum auf", &[])
    }

    fn deleted(&self, title: &str) -> Value {
        self.fake.replies(vec![calls(&[("note_delete", json!({"id": self.id(title)}))]), text("Soll ich?")]);
        say(&self.core, "Lösch das", &[])
    }

    fn state(&self) -> Option<DraftState> {
        self.ws.store().draft().unwrap().map(|draft| draft.state)
    }

    /// The model takes the user's words for `decision` about the one open question.
    fn answered(&self, words: &str, decision: &str, then: Vec<Value>) -> Value {
        let id = open(&self.core)[0]["id"].clone();
        let mut replies = vec![calls(&[("confirm_decide", json!({"id": id, "decision": decision, "named": "entry.draft"}))])];
        replies.extend(then);
        self.fake.replies(replies);
        say(&self.core, words, &[])
    }

    fn undo(&self) -> Value {
        self.fake.replies(vec![calls(&[("entry_undo", json!({}))]), text("Gut.")]);
        say(&self.core, "Rückgängig", &[])["done"][0]["result"].clone()
    }
}

#[test]
fn a_rebuild_is_one_question_and_one_step() {
    let s = studio();
    let r = s.rebuilt();
    assert_eq!((&r["kind"], &r["text"], r.get("abandoned")), (&json!("answer"), &json!("Passt das so?"), None));
    assert_eq!(r["replies"], json!([]), "nothing is done yet, so there is no card for it");
    let q = &r["open"][0];
    assert_eq!((&q["action"], &q["risk"], &q["asked"]), (&json!("entry.draft"), &json!("act"), &json!(true)), "{q}");
    assert_eq!((&q["spoken"], &q["draft"]["revision"], q.get("yes_text")), (&json!("4 Notizen verschoben"), &json!(1), None), "{q}");
    assert_eq!((s.notes_in("Neu").len(), s.state()), (0, Some(DraftState::Previewing)));
    let r = yes(&s.core);
    assert_eq!((&r["kind"], &r["done"][0]["result"], &r["open"]), (&json!("decided"), &json!({"ok": true, "draft": "kept"}), &json!([])), "{r}");
    assert_eq!((s.notes_in("Neu").len(), s.state()), (4, None));
    assert_eq!(r["usage"]["rounds"], 0, "nothing was asked again, whatever the turn before it took");
    let shown = s.fake.0.lock().unwrap().events.iter().find(|e| e["action"] == "entry.draft").map(|e| e["word"].clone());
    assert_eq!(shown, Some(json!("Vorschlag")), "not the word of the module's undo");
    assert_eq!(s.undo()["undone"].as_array().unwrap().len(), 4);
    assert_eq!((s.notes_in("Neu").len(), s.ws.store().open_steps().unwrap().len()), (0, 0));
}

#[test]
fn a_no_discards_it_and_names_what_goes_along() {
    for cancelled in [false, true] {
        let s = studio();
        s.fake.replies(vec![calls(&[("note_create", json!({"title": "Milch", "folder": "Neu"})), ("entry_draft", json!({}))]), s.moves(&["A"]), text("So?")]);
        say(&s.core, "Notier Milch und räum auf", &[]);
        let result = if cancelled {
            let id = open(&s.core)[0]["id"].as_str().unwrap().to_string();
            let r: Value = serde_json::from_str(&s.core.agent_cancel(id)).unwrap();
            assert_eq!((&r["kind"], &r["open"]), (&json!("cancelled"), &json!([])));
            r["result"].clone()
        } else {
            answer(&s.core, false)["done"][0]["result"].clone()
        };
        assert_eq!(result, json!({"ok": true, "draft": "discarded", "undone": [{"kind": "note", "title": "Milch"}]}));
        assert_eq!((s.notes_in("Neu").len(), s.notes_in("Alt").len(), s.state()), (0, 6, None));
        assert_eq!(s.rebuilt()["open"].as_array().unwrap().len(), 1, "the next one is free to begin");
    }
}

/// Whichever way a turn ends without an answer: the draft goes, what was changed before it is there, and nothing is in the
/// way of the next.
#[test]
fn a_turn_without_an_answer_gives_the_draft_up() {
    let begun = |s: &Studio| vec![(200, s.moves(&["A"])), (200, calls(&[("entry_draft", json!({}))])), (200, s.moves(&["B"]))];
    let failures: [(&str, Vec<(u16, Value)>); 3] = [
        ("network", vec![]),
        ("authentication", vec![(401, json!({"error": {"message": "no"}}))]),
        ("steps", (0..40).map(|_| (200, calls(&[("note_tree", json!({}))]))).collect()),
    ];
    for (error, then) in failures {
        let s = studio();
        s.fake.0.lock().unwrap().answers = begun(&s).into_iter().chain(then).collect();
        let r = say(&s.core, "Räum auf", &[]);
        assert_eq!((&r["kind"], &r["error"]), (&json!("failed"), &json!(error)), "{r}");
        assert_eq!((&r["abandoned"], &r["open"]), (&json!({"back": [{"kind": "note", "title": "A"}], "missing": []}), &json!([])));
        assert_eq!((s.notes_in("Neu"), s.state()), (vec!["A".to_string()], None), "{error}");
        assert_eq!(s.undo()["undone"][0]["title"], "A");
        assert_eq!(s.rebuilt()["open"].as_array().unwrap().len(), 1, "{error}");
    }
}

#[test]
fn an_exception_of_the_app_gives_the_draft_up() {
    let s = studio();
    s.fake.replies(vec![s.moves(&["A"]), calls(&[("entry_draft", json!({}))]), calls(&[("app_open", json!({"app": "Karten"}))])]);
    s.fake.on_call(|_, _| panic!("the app threw"));
    assert!(catch_unwind(AssertUnwindSafe(|| say(&s.core, "Räum auf", &[]))).is_err());
    assert_eq!((s.notes_in("Neu"), s.state()), (vec!["A".to_string()], None));
    s.fake.on_call(|_, _| json!({"ok": true}));
    assert_eq!(s.deleted("F")["open"].as_array().unwrap().len(), 1);
}

/// A stop is one more way for a turn to end without a question: what was only in the draft is not told as done.
#[test]
fn a_stop_gives_the_draft_up() {
    let s = studio();
    s.fake.replies(vec![s.moves(&["A"]), calls(&[("entry_draft", json!({}))]), s.moves(&["B"]), calls(&[("app_open", json!({"app": "Karten"}))])]);
    let core = s.core.clone();
    s.fake.on_call(move |_, _| {
        core.agent_stop("t1".into());
        json!({"ok": true})
    });
    let r = say_with(&s.core, "Räum auf und öffne Karten", &[], json!({"turn": "t1"}));
    assert_eq!((&r["kind"], r.get("text"), &r["open"]), (&json!("stopped"), None, &json!([])), "{r}");
    let done: Vec<&Value> = r["done"].as_array().unwrap().iter().map(|d| &d["id"]).collect();
    assert_eq!(done, ["note.move", "app.open"], "B was only moved in the draft: {r}");
    assert_eq!(r["abandoned"], json!({"back": [{"kind": "note", "title": "A"}], "missing": []}));
    assert_eq!((s.notes_in("Neu"), s.state()), (vec!["A".to_string()], None));
}

#[test]
fn any_clear_yes_counts_unless_something_is_deleted() {
    let s = studio();
    s.rebuilt();
    let r = s.answered("Sieht gut aus", "yes", vec![text("Fertig.")]);
    assert_eq!((&r["kind"], s.notes_in("Neu").len(), &r["open"]), (&json!("answer"), 4, &json!([])), "{r}");
    let q = s.deleted("E")["open"][0].clone();
    assert_eq!((&q["risk"], &q["yes_text"], &q["spoken"]), (&json!("delete"), &json!("Ja, 1 Notiz löschen"), &json!("1 Notiz gelöscht: E")), "{q}");
    let r = s.answered("Sieht gut aus", "yes", vec![]);
    assert_eq!((&r["kind"], &r["needs_named"], &r["yes_text"]), (&json!("confirm"), &json!(true), &json!("Ja, 1 Notiz löschen")), "{r}");
    assert_eq!(s.notes_in("Alt"), ["E", "F"]);
    let r = s.answered("Ja, 1 Notiz löschen", "yes", vec![text("Fertig.")]);
    assert_eq!((&r["kind"], s.notes_in("Alt")), (&json!("answer"), vec!["F".to_string()]), "{r}");
    s.undo();
    assert_eq!(s.notes_in("Alt"), ["E", "F"]);
}

#[test]
fn a_wish_goes_on_in_the_same_draft_and_is_asked_about_anew() {
    let s = studio();
    let first = s.rebuilt()["open"][0].clone();
    let r = s.answered("Nimm E auch mit", "change", vec![s.moves(&["E"]), text("Und so?")]);
    let next = &r["open"][0];
    assert_eq!((&next["spoken"], &next["draft"]["id"], &next["draft"]["revision"]), (&json!("5 Notizen verschoben"), &first["draft"]["id"], &json!(2)), "{r}");
    assert_ne!(next["id"], first["id"]);
    assert_eq!(decide(&s.core, first["id"].as_str().unwrap(), true)["error"], "not_found", "an old button does nothing");
    assert_eq!(s.notes_in("Neu").len(), 0);
    yes(&s.core);
    assert_eq!(s.notes_in("Neu").len(), 5);
    s.undo();
    assert_eq!(s.notes_in("Neu").len(), 0, "all of it is one step");
}

#[test]
fn a_draft_that_nothing_was_changed_in_since_it_was_shown_outlives_a_failure() {
    let s = studio();
    s.rebuilt();
    let r = s.answered("Mach es anders", "change", vec![]);
    assert_eq!((&r["kind"], r.get("abandoned"), s.state()), (&json!("failed"), None, Some(DraftState::Previewing)), "{r}");
    assert_eq!((&r["open"][0]["spoken"], &r["open"][0]["asked"]), (&json!("4 Notizen verschoben"), &json!(false)), "{r}");
    // half changed it is neither what the user has seen nor what they want
    let r = s.answered("Mach es anders", "change", vec![s.moves(&["E"])]);
    assert_eq!((&r["kind"], r["abandoned"].is_object(), s.state()), (&json!("failed"), true, None), "{r}");
    assert_eq!((open(&s.core).len(), s.notes_in("Neu")), (0, vec!["A".to_string(), "B".into(), "C".into()]), "what was changed before the draft");
}

#[test]
fn what_is_in_the_way_is_named_and_the_draft_goes_on_waiting() {
    let s = studio();
    let asked = s.rebuilt()["open"][0]["id"].clone();
    s.by_hand(|e| {
        let id = notes::all(e)?.into_iter().find(|(n, _)| n.title == "A").unwrap().0.id;
        note::move_to(e, &id, None)
    });
    let r = yes(&s.core);
    let result = &r["done"][0]["result"];
    assert_eq!((&result["ok"], &result["error"], &result["rows"][0]["title"]), (&json!(false), &json!("draft_conflicts"), &json!("A")), "{r}");
    assert_eq!((s.notes_in("Neu").len(), s.state()), (0, Some(DraftState::Previewing)));
    let again = &r["open"][0];
    assert_eq!((&again["asked"], &again["confirmed"]), (&json!(false), &json!(null)), "{again}");
    assert_ne!(again["id"], asked);
    s.by_hand(|e| {
        let id = notes::all(e)?.into_iter().find(|(n, _)| n.title == "A").unwrap().0.id;
        let old = folder::resolve(e, "Alt")?;
        note::move_to(e, &id, Some(&old))
    });
    yes(&s.core);
    assert_eq!(s.notes_in("Neu").len(), 4, "the same yes works once the way is free");
}

#[test]
fn a_draft_waits_over_a_restart_for_as_long_as_the_user_likes() {
    let s = studio();
    s.fake.replies(vec![calls(&[("app_open", json!({"app": "Karten"}))]), s.moves(&["A", "B", "C", "D"]), text("So?")]);
    let before = say(&s.core, "Öffne Karten und räum auf", &[])["open"][0].clone();
    let (core, fake) = setup_with(Vec::new(), true);
    fake.0.lock().unwrap().later = 8 * 3_600_000;
    let Studio { dir, .. } = s;
    let ws = open_in(&dir, &core);
    let s = Studio { core, fake, ws, dir };
    let q = open(&s.core)[0].clone();
    assert_eq!((&q["draft"], &q["spoken"], &q["asked"]), (&before["draft"], &before["spoken"], &json!(false)), "{q}");
    let r = s.answered("Ja", "yes", vec![]);
    assert_eq!((&r["kind"], s.notes_in("Neu").len()), (&json!("confirm"), 0), "a word counts only for what Iris has just asked: {r}");
    let r = yes(&s.core);
    assert_eq!((r["kind"].as_str(), s.notes_in("Neu").len()), (Some("failed"), 4), "the model has no answer left, the yes counts: {r}");
    let undone = s.undo();
    assert_eq!((undone["undone"].as_array().unwrap().len(), &undone["not_undone"][0]["did"]), (4, &json!("app.open")), "{undone}");
    assert_eq!(s.notes_in("Neu").len(), 0);
}

#[test]
fn what_is_urgent_runs_at_once_and_what_asks_waits_for_the_answer() {
    let s = studio();
    let event = json!({"title": "Zahnarzt", "date": "2026-11-20", "time": "10:00"});
    s.fake.replies(vec![s.moves(&["A", "B", "C", "D"]), calls(&[("timer_set", json!({"seconds": 600, "label": "Tee"})), ("calendar_event", event)]), text("So?")]);
    let r = say(&s.core, "Räum auf, Tee zehn Minuten, und Zahnarzt am Freitag um zehn", &[]);
    assert_eq!(r["done"].as_array().unwrap().iter().find(|d| d["id"] == "timer.set").unwrap()["result"]["ok"], true);
    assert_eq!((&told(&s.fake)["error"], &r["open"][0]["args"]["done"]), (&json!("draft_confirming"), &json!(["timer.set"])), "{r}");
    assert_eq!(s.fake.0.lock().unwrap().entries.len(), 1);
    // another request may ask about something of its own meanwhile
    s.fake.replies(vec![calls(&[("notification_reply", json!({"from": "Alex", "message": "Bin gleich da"}))])]);
    s.fake.0.lock().unwrap().notices = vec![notice("k1", "Messenger", "Alex")];
    let r = say(&s.core, "Sag Alex, dass ich gleich da bin", &[]);
    assert_eq!((&r["kind"], r["open"].as_array().unwrap().len()), (&json!("confirm"), 2), "{r}");
    s.fake.replies(vec![text("Gesendet.")]);
    decide(&s.core, r["id"].as_str().unwrap(), true);
    assert_eq!((open(&s.core).len(), s.state()), (1, Some(DraftState::Previewing)));
    yes(&s.core);
    assert_eq!(s.notes_in("Neu").len(), 4);
}

/// Only the user says yes, and only to what Iris has just asked.
#[test]
fn a_yes_that_means_something_else_leaves_the_draft_alone() {
    let s = studio();
    let draft = s.rebuilt()["open"][0]["id"].clone();
    let decided = |id: &Value| calls(&[("confirm_decide", json!({"id": id, "decision": "yes", "named": "entry.draft"}))]);
    s.fake.0.lock().unwrap().notices = vec![notice("k1", "Messenger", "Alex")];
    s.fake.replies(vec![calls(&[("notification_read", json!({}))]), decided(&draft), text("Alex fragt etwas.")]);
    say(&s.core, "Lies mir erst meine Nachrichten vor", &[]);
    assert_eq!((&told(&s.fake)["error"], s.notes_in("Neu").len()), (&json!("too_late"), 0), "a notification may say yes, too");

    s.fake.replies(vec![calls(&[("notification_reply", json!({"from": "Alex", "message": "Bin gleich da"}))])]);
    let reply = say(&s.core, "Sag Alex, dass ich gleich da bin", &[])["id"].clone();
    s.fake.replies(vec![decided(&draft)]);
    let r = say(&s.core, "Ja", &[]);
    assert_eq!((&r["kind"], &r["id"], s.notes_in("Neu").len()), (&json!("confirm"), &draft, 0), "the last question was about Alex: {r}");

    s.fake.0.lock().unwrap().later = 11 * 60_000;
    assert_eq!(decide(&s.core, reply.as_str().unwrap(), true)["error"], "expired");
    assert_eq!((open(&s.core)[0]["id"].clone(), s.state()), (draft, Some(DraftState::Previewing)), "a draft has no such limit");
    yes(&s.core);
    assert_eq!(s.notes_in("Neu").len(), 4);
}

#[test]
fn a_draft_that_leaves_everything_as_it_is_asks_nothing() {
    let s = studio();
    let once_more = calls(&[("note_create_folder", json!({"folder": "Neu/Ideen"})), ("note_delete_folder", json!({"folder": "Neu/Ideen"}))]);
    s.fake.replies(vec![calls(&[("entry_draft", json!({}))]), once_more, text("Alles bleibt, wie es ist.")]);
    let r = say(&s.core, "Räum auf", &[]);
    assert_eq!((&r["kind"], &r["open"], s.state()), (&json!("answer"), &json!([]), None), "{r}");
}

#[test]
fn an_app_that_shows_no_drafts_is_asked_about_none() {
    let dir = tempfile::tempdir().unwrap();
    let (core, fake) = setup_with(Vec::new(), true);
    let ws = Workspace::over(iris_store::Workspace::open(dir.path()).unwrap());
    core.set_workspace(ws.clone());
    fake.replies(vec![calls(&[("load_module", json!({"modules": ["note"]}))]), calls(&[("entry_draft", json!({}))]), text("Gut.")]);
    say(&core, "Räum auf", &[]);
    let sent = fake.0.lock().unwrap().requests[1]["tools"].to_string();
    assert!(sent.contains("note_create") && !sent.contains("entry_draft") && !sent.contains("note_merge"));
    assert_eq!((&told(&fake)["ok"], ws.store().draft().unwrap()), (&json!(false), None));
}
