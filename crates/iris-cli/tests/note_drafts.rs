//! What the tools do in a draft: when one begins by itself, that everything after it goes there, and that the notes stay
//! as they are until the user agrees. Invented examples.

mod workspace_room;

use iris_cli::{FakeHost, Session};
use iris_core::actions::registry;
use iris_core::StepId;
use iris_skills::Proposal;
use iris_store::notes::{self, folder, note, Sort};
use iris_store::workspace::{DraftState, OpenDraft};
use iris_store::Workspace;
use serde_json::{json, Value};
use std::sync::Arc;
use tempfile::TempDir;
use workspace_room::*;

const NOW: i64 = 1_795_006_800_000;

/// A room whose workspace is a file, as a draft needs one, with an app that asks about drafts.
fn studio() -> (Room, TempDir) {
    studio_with(|ws| ws)
}

fn studio_with(limits: impl FnOnce(Workspace) -> Workspace) -> (Room, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let s = Session::new(NOW, "Europe/Berlin", "de");
    let clock: Arc<FakeHost> = s.host.clone();
    let ws = Workspace::open(dir.path()).unwrap().with_clock(move || clock.0.lock().unwrap().now_ms);
    let mut r = room_over(s, Arc::new(limits(ws)));
    r.s.engine.set_previews(true);
    (r, dir)
}

/// The same with the notes "A" to "F" in "Alt", each with a line of its own, and an empty folder "Neu".
fn six() -> (Room, TempDir) {
    let (r, dir) = studio();
    r.by_hand(|e| {
        let old = folder::create(e, None, "Alt", Sort::default())?;
        folder::create(e, None, "Neu", Sort::default())?;
        ["A", "B", "C", "D", "E", "F"].iter().try_for_each(|title| note::create(e, Some(&old), title, &format!("Das ist {title}.")).map(drop))
    });
    (r, dir)
}

fn moved(r: &mut Room, step: StepId, title: &str) -> Value {
    let id = r.id(title);
    r.act(step, "note.move", json!({"id": id, "folder": "Neu"}))
}

/// The titles in a folder as the workspace has them, whatever a draft says.
fn in_folder(r: &Room, name: &str) -> Vec<String> {
    let found = r.ws.try_read(|r| {
        let id = folder::resolve(r, name)?;
        Ok(notes::all(r)?.into_iter().filter(|(n, _)| n.folder_id.as_deref() == Some(&id)).map(|(n, _)| n.title).collect::<Vec<_>>())
    });
    let mut titles = found.unwrap();
    titles.sort();
    titles
}

fn open(r: &Room) -> OpenDraft {
    let draft = r.ws.draft().unwrap().expect("there is a draft");
    r.ws.open_draft(&draft.id).unwrap()
}

fn proposal(r: &Room, lang: &str) -> Option<Proposal> {
    iris_skills::proposal(&open(r), &r.s.engine.words(lang).unwrap()).unwrap()
}

/// The user agrees.
fn agreed(r: &Room) {
    let mut draft = r.ws.draft().unwrap().unwrap();
    if draft.state == DraftState::Building {
        draft = r.ws.freeze_draft(&draft.id).unwrap();
    }
    r.ws.commit_draft(&draft.id, draft.revision).unwrap();
}

#[test]
fn the_fourth_changed_note_takes_the_others_into_a_draft() {
    let (mut r, _dir) = six();
    let step = r.step();
    for title in ["A", "B", "C"] {
        assert_eq!(moved(&mut r, step, title).get("preview"), None);
    }
    assert_eq!(in_folder(&r, "Neu"), ["A", "B", "C"], "three are changed at once");
    let fourth = moved(&mut r, step, "D");
    assert_eq!((&fourth["ok"], &fourth["folder"], &fourth["preview"]), (&json!(true), &json!("Neu"), &json!(true)));
    assert!(in_folder(&r, "Neu").is_empty(), "none counts until the user agrees");
    let tree = r.act(step, "note.tree", json!({"folder": "Neu"}));
    assert_eq!(tree["total"], 4, "the model sees what it has made: {tree}");
    assert_eq!(proposal(&r, "de").unwrap().spoken, "4 Notizen verschoben");
    agreed(&r);
    assert_eq!(in_folder(&r, "Neu"), ["A", "B", "C", "D"]);
}

#[test]
fn several_deletions_are_one_draft_and_ask_nobody_in_between() {
    let (mut r, _dir) = six();
    let step = r.step();
    for title in ["A", "B", "C", "D"] {
        let id = r.id(title);
        let gone = r.act(step, "note.delete", json!({"id": id}));
        assert_eq!((&gone["ok"], &gone["preview"]), (&json!(true), &json!(true)), "{gone}");
    }
    assert_eq!(in_folder(&r, "Alt").len(), 6);
    let asked = proposal(&r, "de").unwrap();
    assert_eq!(asked.spoken, "4 Notizen gelöscht: A, B, C und 1 mehr");
    assert_eq!(asked.yes.as_deref(), Some("Ja, 4 Notizen löschen"));
    assert_eq!(Value::Object(asked.facts), json!({"counts": {"note": {"removed": 4}}, "deleted": ["A", "B", "C", "D"]}));
    agreed(&r);
    assert_eq!(in_folder(&r, "Alt"), ["E", "F"]);
}

#[test]
fn everything_after_the_beginning_goes_into_the_draft() {
    let (mut r, _dir) = six();
    let step = r.step();
    assert_eq!(r.act(step, "entry.draft", json!({})), json!({"ok": true, "preview": true}));
    assert_eq!(r.act(step, "entry.draft", json!({})), json!({"ok": true, "preview": true}), "asked for twice");
    let id = r.id("A");
    assert_eq!(r.act(step, "note.create", json!({"title": "Plan", "folder": "Neu"}))["preview"], true);
    assert_eq!(r.act(step, "note.append", json!({"id": id, "text": "Noch ein Satz."}))["preview"], true);
    assert_eq!(r.act(step, "tag.list", json!({})).get("preview"), None, "looking changes nothing");
    assert_eq!(proposal(&r, "de").unwrap().spoken, "1 neue Notiz, 1 Notiz geändert");
    assert_eq!(proposal(&r, "en").unwrap().spoken, "1 new note, 1 note changed");
    assert!(in_folder(&r, "Neu").is_empty());
    let draft = r.ws.draft().unwrap().unwrap();
    r.ws.freeze_draft(&draft.id).unwrap();
    r.ws.reject_draft(&draft.id).unwrap();
    assert!(in_folder(&r, "Neu").is_empty() && r.notes().len() == 6, "after a no nothing of it is there");
}

#[test]
fn a_note_is_rewritten_in_part_or_as_a_whole() {
    let (mut r, _dir) = studio();
    r.by_hand(|e| note::create(e, None, "Plan", "eins\nzwei\ndrei\nvier").map(drop));
    let (id, step) = (r.id("Plan"), r.step());
    let mut rewrite = |args: Value| {
        let mut all = json!({"id": id});
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        let result = r.act(step, "note.rewrite", all);
        let text = r.ws.draft().unwrap().map(|draft| r.ws.open_draft(&draft.id).unwrap().try_read(notes::all).unwrap()[0].1.clone());
        (result, text.unwrap_or_default())
    };
    let (part, text) = rewrite(json!({"text": "2\n3", "first": 2, "last": 3}));
    assert_eq!((&part["lines"], &part["lines_before"], part.get("text")), (&json!(4), &json!(4), None), "{part}");
    assert_eq!(text, "eins\n2\n3\nvier");
    assert_eq!(rewrite(json!({"text": "Ende", "first": 3})).1, "eins\n2\nEnde");
    let refused = |at: &str| json!({"ok": false, "error": "invalid", "at": at});
    assert_eq!(rewrite(json!({"text": "x", "first": 3, "last": 2})).0, refused("last"));
    assert_eq!(rewrite(json!({"text": "x", "last": 9})).0, refused("last"));
    assert_eq!(rewrite(json!({"text": "x", "first": 9})).0, refused("first"));
    assert_eq!(rewrite(json!({"text": "Ganz neu"})), (json!({"ok": true, "id": id, "title": "Plan", "lines": 1, "lines_before": 3, "preview": true}), "Ganz neu".into()));
    assert_eq!(rewrite(json!({"text": ""})).1, "");
    assert_eq!(rewrite(json!({"text": "Wieder da"})).1, "Wieder da", "an empty note takes a text too");
}

#[test]
fn merged_notes_are_no_deletion_until_their_text_is_gone() {
    let (mut r, _dir) = six();
    let (a, b, c, step) = (r.id("A"), r.id("B"), r.id("C"), r.step());
    let merged = r.act(step, "note.merge", json!({"ids": [b, c], "into": a}));
    assert_eq!((&merged["title"], &merged["merged"], &merged["preview"]), (&json!("A"), &json!(["B", "C"]), &json!(true)), "{merged}");
    assert!(!merged.to_string().contains("Das ist"), "only what changed, not the text");
    let asked = proposal(&r, "de").unwrap();
    assert_eq!((asked.spoken.as_str(), asked.yes), ("1 Notiz geändert, 2 Notizen zusammengeführt", None));
    assert_eq!(asked.facts["merged"], json!([{"title": "B", "into": "A"}, {"title": "C", "into": "A"}]));
    r.act(step, "note.rewrite", json!({"id": a, "text": "## B\n\nDas ist B."}));
    let asked = proposal(&r, "de").unwrap();
    assert_eq!(asked.spoken, "1 Notiz geändert, 1 Notiz zusammengeführt, 1 Notiz gelöscht: C, Text aus 1 Notiz gelöscht: A");
    assert_eq!(asked.yes.as_deref(), Some("Ja, 1 Notiz und Text aus 1 Notiz löschen"));
    let twice = r.act(step, "note.merge", json!({"ids": [a], "into": a}));
    assert_eq!((&twice["error"], &twice["at"]), (&json!("invalid"), &json!("ids[0]")));
}

#[test]
fn a_host_that_shows_no_drafts_gets_none() {
    let (mut r, _dir) = six();
    r.s.engine.set_previews(false);
    let offered = |r: &Room| r.s.engine.available_actions().iter().map(|a| a.id.clone()).collect::<Vec<_>>();
    let new = ["entry.draft", "note.rewrite", "note.merge"].map(String::from);
    assert!(new.iter().all(|id| !offered(&r).contains(id)));
    let step = r.step();
    for title in ["A", "B", "C", "D", "E"] {
        assert_eq!(moved(&mut r, step, title).get("preview"), None);
    }
    let id = r.id("F");
    let asked = r.asks("note.delete", json!({"id": id})).unwrap();
    assert_eq!(r.act(step, "note.delete", json!({"id": id}))["ok"], false, "nobody was asked");
    assert_eq!(r.does(&asked).get("preview"), None);
    assert_eq!((r.ws.draft().unwrap(), r.notes().len()), (None, 5));
    r.s.engine.set_previews(true);
    assert!(new.iter().all(|id| offered(&r).contains(id)));
}

#[test]
fn a_sentence_without_the_model_begins_no_draft() {
    let (mut r, _dir) = six();
    r.s.engine.process("Neue Notiz: Fahrrad putzen", "de");
    r.s.engine.process("Lösche die Notiz Fahrrad putzen", "de");
    assert_eq!((r.ws.draft().unwrap(), r.notes().len()), (None, 6));
}

#[test]
fn another_request_goes_on_beside_a_waiting_draft_but_gets_none_of_its_own() {
    let (mut r, _dir) = six();
    let step = r.step();
    let a = r.id("A");
    r.act(step, "note.delete", json!({"id": a}));
    let draft = r.ws.draft().unwrap().unwrap();
    r.ws.freeze_draft(&draft.id).unwrap();
    r.s.engine.settle(&[step]);
    let later = r.step();
    assert_eq!(r.act(later, "note.create", json!({"title": "Milch", "folder": "Neu"})).get("preview"), None);
    assert_eq!(in_folder(&r, "Neu"), ["Milch"]);
    let b = r.id("B");
    assert_eq!(r.act(later, "note.delete", json!({"id": b})), json!({"ok": false, "error": "draft_exists"}));
    assert_eq!(r.act(later, "note.read", json!({"id": a}))["title"], "A", "it sees the notes as they are");
    r.s.engine.settle(&[step]);
    assert_eq!(r.ws.draft().unwrap().unwrap().state, DraftState::Previewing);
    agreed(&r);
    assert_eq!(r.notes(), ["B", "C", "D", "E", "F", "Milch"]);
}

#[test]
fn the_inbox_is_there_before_a_draft_needs_it() {
    let (mut r, _dir) = six();
    let step = r.step();
    r.act(step, "entry.draft", json!({}));
    assert_eq!(r.act(step, "note.create", json!({"title": "Milch"}))["folder"], "Eingang");
    let gone = r.act(step, "note.delete_folder", json!({"folder": "Eingang"}));
    assert_eq!((&gone["ok"], &gone["notes"]), (&json!(true), &json!(1)), "{gone}");
    assert_eq!(gone["stays"], true, "the inbox itself stays, for a draft cannot make another: {gone}");
    assert_eq!(r.act(step, "note.create", json!({"title": "Brot"}))["folder"], "Eingang");
    agreed(&r);
    let next = r.call("note.create", json!({"title": "Käse"}));
    assert_eq!(next["folder"], "Eingang");
    assert_eq!(in_folder(&r, "Eingang"), ["Brot", "Käse"]);
}

#[test]
fn too_many_notes_for_one_draft_are_rebuilt_folder_by_folder() {
    let (mut r, _dir) = studio_with(|ws| ws.with_draft_limit(20_000));
    r.by_hand(|e| {
        for name in ["Schule", "Reise"] {
            let folder = folder::create(e, None, name, Sort::default())?;
            (0..4).try_for_each(|n| note::create(e, Some(&folder), &format!("{name} {n}"), &"x".repeat(4_000)).map(drop))?;
        }
        Ok(())
    });
    let step = r.step();
    assert_eq!(r.act(step, "entry.draft", json!({})), json!({"ok": false, "error": "too_large"}));
    assert_eq!(r.act(step, "entry.draft", json!({"folder": "Schuhe"}))["at"], "folder");
    let (id, other) = (r.id("Schule 1"), r.id("Reise 1"));
    assert_eq!(r.act(step, "note.delete", json!({"id": r.id("Schule 0")}))["preview"], true, "it finds its folder itself");
    assert_eq!(r.act(step, "entry.draft", json!({})), json!({"ok": true, "only": "Schule", "preview": true}));
    assert_eq!(r.act(step, "note.move", json!({"id": id, "folder": "Reise"}))["folder"], "Reise");
    let first = r.act(step, "note.reorder", json!({"id": id}));
    assert_eq!((&first["ok"], &first["place"]), (&json!(true), &json!("last")), "{first}");
    let inside = r.id("Schule 2");
    assert_eq!(r.act(step, "note.reorder", json!({"id": inside})).get("place"), None);
    let outside = r.act(step, "note.delete", json!({"id": other}));
    assert_eq!(outside["ok"], false, "{outside}");
    agreed(&r);
    assert_eq!(in_folder(&r, "Reise"), ["Reise 0", "Reise 1", "Reise 2", "Reise 3", "Schule 1"]);
}

#[test]
fn a_rename_and_what_is_wrong_with_a_call_read_the_same_in_a_draft() {
    let (mut r, _dir) = six();
    let step = r.step();
    r.act(step, "entry.draft", json!({}));
    let id = r.id("A");
    assert_eq!(r.act(step, "note.rename", json!({"id": id, "title": "Anfang"})), json!({"ok": true, "id": id, "title": "Anfang", "folder": "Alt", "was": "A", "preview": true}));
    assert_eq!(r.act(step, "note.rename", json!({"id": "zzzz", "title": "x"})), json!({"ok": false, "error": "not_found", "at": "id", "value": "zzzz"}));
    assert_eq!(r.act(step, "note.create_folder", json!({"folder": "Neu"}))["error"], "name_taken");
}

#[test]
fn only_changes_of_the_workspace_have_a_preview() {
    let with: Vec<&str> = registry().all().iter().filter(|a| a.preview).map(|a| a.id.as_str()).collect();
    assert_eq!(with, ["list.delete", "list.delete_section", "list.delete_items", "note.rewrite", "note.merge", "note.delete", "note.delete_folder", "tag.delete"]);
}
