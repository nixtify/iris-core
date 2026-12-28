//! The workspace across the boundary, as a screen uses it. Invented examples.

use iris_ffi::{Workspace, WorkspaceError, WorkspaceListener};
use iris_store::tags;
use iris_store::workspace::{Origin, State};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<Vec<String>>>>);

impl WorkspaceListener for Heard {
    fn changed(&self, tables: Vec<String>) {
        self.0.lock().unwrap().push(tables);
    }
}

fn room() -> Arc<Workspace> {
    Workspace::over(iris_store::Workspace::in_memory().unwrap())
}

fn read(answer: String) -> Value {
    serde_json::from_str(&answer).unwrap()
}

fn query(ws: &Workspace, request: Value) -> Value {
    let answer = read(ws.query(request.to_string()));
    assert_eq!(answer["ok"], true, "{request}: {answer}");
    answer
}

fn try_apply(ws: &Workspace, request: Value) -> Value {
    read(ws.apply(request.to_string()))
}

/// One step of the person with these changes.
fn apply(ws: &Workspace, changes: Value) -> Value {
    let answer = try_apply(ws, json!({"changes": changes}));
    assert_eq!(answer["ok"], true, "{changes}: {answer}");
    answer
}

fn id(answer: &Value, at: usize) -> &str {
    answer["ids"][at].as_str().unwrap()
}

fn error(answer: &Value) -> &str {
    assert_eq!(answer["ok"], false, "{answer}");
    answer["error"].as_str().unwrap()
}

fn titles(ws: &Workspace) -> Vec<String> {
    let mut titles: Vec<String> = query(ws, json!({"get": "notes"}))["notes"].as_array().unwrap().iter().map(|n| n["title"].as_str().unwrap().to_string()).collect();
    titles.sort();
    titles
}

fn top(ws: &Workspace) -> Value {
    query(ws, json!({"get": "folder", "id": null}))
}

fn column(rows: &Value, name: &str) -> Vec<Value> {
    rows.as_array().unwrap().iter().map(|row| row[name].clone()).collect()
}

#[test]
fn a_file_is_opened_and_tells_its_listener_what_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes").to_str().unwrap().to_string();
    let heard = Heard::default();
    let ws = Workspace::open(path.clone(), Box::new(heard.clone())).unwrap();
    let made = apply(&ws, json!([{"do": "note.create", "folder_id": null, "body": "Milch\nholen"}]));
    apply(&ws, json!([{"do": "note.tag", "id": id(&made, 0), "add": ["laden"]}]));
    query(&ws, json!({"get": "notes"}));
    assert_eq!(*heard.0.lock().unwrap(), [vec!["note"], vec!["tag", "note_tag"]].map(|tables| tables.into_iter().map(String::from).collect::<Vec<_>>()));
    drop(ws);
    assert_eq!(titles(&Workspace::open(path, Box::new(heard)).unwrap()), ["Milch"]);
}

#[test]
fn a_file_of_a_newer_version_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap().to_string();
    let open = || Workspace::open(path.clone(), Box::new(Heard::default()));
    drop(open().unwrap());
    // what a later version writes, in the header of the file: the number of the schema
    let file = dir.path().join("workspace.db");
    let mut bytes = std::fs::read(&file).unwrap();
    bytes[60..64].copy_from_slice(&999u32.to_be_bytes());
    std::fs::write(&file, bytes).unwrap();
    let WorkspaceError::Failed { code } = open().err().unwrap();
    assert_eq!(code, "newer");
    let nowhere = Workspace::open(file.to_str().unwrap().into(), Box::new(Heard::default()));
    let WorkspaceError::Failed { code } = nowhere.err().unwrap();
    assert_eq!(code, "failed");
}

#[test]
fn a_folder_is_listed_with_counts_previews_and_its_path() {
    let ws = room();
    let school = apply(&ws, json!([{"do": "folder.create", "parent_id": null, "name": "Schule", "sort": "name"}]));
    let maths = apply(&ws, json!([{"do": "folder.create", "parent_id": id(&school, 0), "name": "Mathe"}]));
    apply(&ws, json!([
        {"do": "note.create", "folder_id": id(&maths, 0), "title": "Formeln", "body": "# Formeln\n**a** und b"},
        {"do": "note.create", "folder_id": id(&school, 0), "title": "Termine"},
        {"do": "note.create", "folder_id": id(&school, 0), "title": "Bücher"},
    ]));
    let all = top(&ws);
    assert_eq!((&all["path"], column(&all["folders"], "name"), column(&all["folders"], "notes")), (&json!([]), vec![json!("Schule")], vec![json!(3)]));
    let inside = query(&ws, json!({"get": "folder", "id": id(&school, 0)}));
    assert_eq!((&inside["path"], column(&inside["folders"], "name"), column(&inside["notes"], "title")), (&json!([{"id": id(&school, 0), "name": "Schule"}]), vec![json!("Mathe")], vec![json!("Bücher"), json!("Termine")]));
    let way = json!([{"id": id(&school, 0), "name": "Schule"}, {"id": id(&maths, 0), "name": "Mathe"}]);
    let deep = query(&ws, json!({"get": "folder", "id": id(&maths, 0)}));
    assert_eq!((&deep["path"], &deep["notes"][0]["preview"]), (&way, &json!("a und b")));
    assert!(deep["notes"][0].get("body").is_none());
    assert_eq!([&inside, &deep].map(|folder| (&folder["sort"], &folder["desc"])), [(&json!("name"), &json!(false)), (&json!("manual"), &json!(false))]);
    let folders = query(&ws, json!({"get": "folders", "sort": "name"}));
    assert_eq!(folders["folders"], json!([{"id": id(&school, 0), "name": "Schule", "depth": 0}, {"id": id(&maths, 0), "name": "Mathe", "depth": 1}]));
    let note = query(&ws, json!({"get": "note", "id": deep["notes"][0]["id"]}));
    assert_eq!((&note["path"], &note["note"]["body"]), (&way, &json!("# Formeln\n**a** und b")));
}

#[test]
fn the_top_level_takes_the_order_of_the_request() {
    let ws = room();
    apply(&ws, json!([{"do": "note.create", "folder_id": null, "title": "b"}, {"do": "note.create", "folder_id": null, "title": "a"}]));
    let listed = |request: Value| column(&query(&ws, request)["notes"], "title");
    assert_eq!(listed(json!({"get": "folder", "id": null})), ["b", "a"]);
    assert_eq!(listed(json!({"get": "folder", "id": null, "sort": "name"})), ["a", "b"]);
    let backwards = json!({"get": "folder", "id": null, "sort": "name", "desc": true});
    assert_eq!(listed(backwards.clone()), ["b", "a"]);
    let all = query(&ws, backwards);
    assert_eq!((&all["sort"], &all["desc"]), (&json!("name"), &json!(true)));
}

#[test]
fn a_search_shows_where_it_found_the_words() {
    let ws = room();
    let school = apply(&ws, json!([{"do": "folder.create", "parent_id": null, "name": "Schule"}]));
    apply(&ws, json!([{"do": "note.create", "folder_id": id(&school, 0), "title": "Termine", "body": "Am Montag Ausflug"}]));
    let found = query(&ws, json!({"get": "search", "text": "ausflug"}));
    assert_eq!((&found["total"], &found["hits"][0]["path"], &found["hits"][0]["note"]["title"]), (&json!(1), &json!(["Schule"]), &json!("Termine")));
    assert_eq!(found["hits"][0]["found"], json!([{"text": "Am Montag ", "hit": false}, {"text": "Ausflug", "hit": true}]));
    assert_eq!((&found["left_out"], &query(&ws, json!({"get": "search", "text": "ausflug 8"}))["left_out"]), (&json!([]), &json!(["8"])));
}

#[test]
fn tags_come_with_how_many_notes_carry_them() {
    let ws = room();
    let made = apply(&ws, json!([{"do": "note.create", "folder_id": null, "title": "a"}, {"do": "note.create", "folder_id": null, "title": "b"}]));
    let [a, b] = [0, 1].map(|at| id(&made, at));
    apply(&ws, json!([{"do": "note.tag", "id": a, "add": ["Schule", "Bio"]}, {"do": "note.tag", "id": b, "add": ["Schule"]}]));
    let counted = |request: Value| column(&query(&ws, request)["tags"], "notes");
    assert_eq!(column(&query(&ws, json!({"get": "tags", "notes": []}))["tags"], "name"), ["Bio", "Schule"]);
    assert_eq!(counted(json!({"get": "tags", "notes": [a, b]})), [1, 2]);
    let colors = |ws: &Workspace| column(&query(ws, json!({"get": "tags", "notes": []}))["tags"], "color");
    assert_eq!(colors(&ws), ["", ""]);
    let store = ws.store();
    let school = store.try_read(|r| tags::find(r, "Schule")).unwrap().unwrap();
    let step = store.begin_step(Origin::User, None, "").unwrap();
    store.try_edit(&step, |e| tags::set_color(e, &school.id, "blue")).unwrap();
    assert_eq!(colors(&ws), ["", "blue"]);
    assert_eq!(counted(json!({"get": "tags", "notes": [b]})), [0, 1]);
    assert_eq!(counted(json!({"get": "tags", "notes": []})), [0, 0]);
    assert_eq!(error(&read(ws.query(json!({"get": "tags", "notes": ["weg"]}).to_string()))), "not_found");
}

#[test]
fn every_change_of_a_note_and_a_folder_arrives() {
    let ws = room();
    let made = apply(&ws, json!([
        {"do": "folder.create", "parent_id": null, "name": "Alt"},
        {"do": "folder.create", "parent_id": null, "name": "Ziel"},
        {"do": "note.create", "folder_id": null, "title": "x", "body": "alt"},
        {"do": "note.create", "folder_id": null, "title": "y"},
    ]));
    let [old, target, x, y] = [0, 1, 2, 3].map(|at| id(&made, at));
    let done = apply(&ws, json!([
        {"do": "note.update", "id": x, "title": "Neu", "body": "neu\r\nzwei", "pinned": true},
        {"do": "note.tag", "id": x, "add": ["b", "a"]},
        {"do": "note.tag", "id": x, "remove": ["b"]},
        {"do": "note.place", "id": x, "folder_id": target},
        {"do": "note.place", "id": y, "folder_id": target, "slot": "first"},
        {"do": "folder.update", "id": target, "name": "Ablage"},
        {"do": "folder.update", "id": target, "desc": true},
        {"do": "folder.place", "id": target, "parent_id": null, "slot": "first"},
    ]));
    assert_eq!(done["ids"], json!([null, null, null, null, null, null, null, null]));
    assert_eq!(column(&top(&ws)["folders"], "name"), ["Ablage", "Alt"]);
    let inside = query(&ws, json!({"get": "folder", "id": target}));
    assert_eq!((column(&inside["notes"], "title"), &inside["notes"][0]["tags"]), (vec![json!("Neu"), json!("y")], &json!(["a"])));
    assert_eq!(query(&ws, json!({"get": "note", "id": x}))["note"]["body"], "neu\nzwei");
    let folder = &top(&ws)["folders"][0];
    assert_eq!((&folder["sort"], &folder["desc"]), (&json!("manual"), &json!(true)));
    apply(&ws, json!([{"do": "folder.update", "id": target, "sort": "modified"}]));
    let folder = &top(&ws)["folders"][0];
    assert_eq!((&folder["sort"], &folder["desc"]), (&json!("modified"), &json!(true)), "what is not named stays");

    apply(&ws, json!([{"do": "note.place", "id": y, "folder_id": old}, {"do": "note.place", "id": x, "folder_id": old, "slot": {"after": y}}]));
    apply(&ws, json!([{"do": "note.update", "id": x, "pinned": false}]));
    assert_eq!(column(&query(&ws, json!({"get": "folder", "id": old}))["notes"], "title"), ["y", "Neu"]);
    apply(&ws, json!([{"do": "note.delete", "id": y}, {"do": "folder.place", "id": old, "parent_id": target}]));
    let used = try_apply(&ws, json!({"changes": [{"do": "folder.delete", "id": target}]}));
    assert_eq!((error(&used), &used["content"]), ("not_empty", &json!({"folder": 1, "note": 1})));
    apply(&ws, json!([{"do": "folder.delete", "id": target, "with_content": true}]));
    assert_eq!((titles(&ws).len(), &top(&ws)["folders"]), (0, &json!([])));
}

#[test]
fn a_request_is_made_whole_or_not_at_all_and_names_the_field() {
    let ws = room();
    let first = json!({"do": "note.create", "folder_id": null, "title": "bleibt nicht"});
    for (second, code, field, fault) in [
        (json!({"do": "note.create", "folder_id": "weg", "title": "x"}), "not_found", "changes[1].folder_id", Value::Null),
        (json!({"do": "note.create", "folder_id": null, "title": "a\nb"}), "invalid", "changes[1].title", json!("control_character")),
        (json!({"do": "note.create", "folder_id": null}), "invalid", "changes[1].title", json!("empty")),
        (json!({"do": "folder.create", "parent_id": null, "name": "x".repeat(81)}), "invalid", "changes[1].name", json!("too_long")),
        (json!({"do": "note.delete", "id": "weg"}), "not_found", "changes[1].id", Value::Null),
    ] {
        let refused = try_apply(&ws, json!({"changes": [first, second]}));
        assert_eq!((error(&refused), &refused["field"], &refused["fault"]), (code, &json!(field), &fault), "{refused}");
    }
    let made = apply(&ws, json!([first]));
    let tag = try_apply(&ws, json!({"changes": [{"do": "note.tag", "id": id(&made, 0), "add": ["gut", " "]}]}));
    assert_eq!((error(&tag), &tag["field"], &tag["fault"]), ("invalid", &json!("changes[0].add[1]"), &json!("empty")));
    let gone = try_apply(&ws, json!({"changes": [{"do": "note.tag", "id": id(&made, 0), "remove": ["nie"]}]}));
    assert_eq!((error(&gone), &gone["field"]), ("not_found", &json!("changes[0].remove[0]")));
    assert_eq!(titles(&ws), ["bleibt nicht"]);
    assert!(ws.store().open_steps().unwrap().is_empty(), "a request that failed leaves no step");
}

#[test]
fn a_name_that_is_taken_is_told() {
    let ws = room();
    let made = apply(&ws, json!([{"do": "folder.create", "parent_id": null, "name": "Schule"}, {"do": "folder.create", "parent_id": null, "name": "Haushalt"}]));
    let within = apply(&ws, json!([{"do": "folder.create", "parent_id": id(&made, 1), "name": "Schule"}]));
    for change in [json!({"do": "folder.create", "parent_id": null, "name": "Schule"}), json!({"do": "folder.place", "id": id(&within, 0), "parent_id": null})] {
        let refused = try_apply(&ws, json!({"changes": [change]}));
        assert_eq!((error(&refused), &refused["name"]), ("name_taken", &json!("Schule")));
    }
}

#[test]
fn what_is_not_as_documented_is_no_request() {
    let ws = room();
    for request in [
        json!({"changes": [{"do": "note.create", "title": "ohne Ordner"}]}),
        json!({"changes": [{"do": "note.place", "id": "x"}]}),
        json!({"changes": [{"do": "note.update", "id": "x", "titel": "y"}]}),
        json!({"changes": [{"do": "note.burn", "id": "x"}]}),
        json!({"changes": [], "origin": "import"}),
        json!({}),
    ] {
        assert_eq!(error(&try_apply(&ws, request.clone())), "protocol", "{request}");
    }
    for request in [json!({"get": "folder"}), json!({"get": "alles"}), json!({"get": "notes", "sort": "name"}), json!([])] {
        assert_eq!(error(&read(ws.query(request.to_string()))), "protocol", "{request}");
    }
    assert_eq!(error(&read(ws.query("kein JSON".into()))), "protocol");
}

#[test]
fn typing_into_a_note_is_one_step() {
    let ws = room();
    let made = apply(&ws, json!([{"do": "note.create", "folder_id": null, "title": "Idee"}]));
    let write = |text: &str, step: &Value, keep_open: bool| {
        let answer = try_apply(&ws, json!({"changes": [{"do": "note.update", "id": id(&made, 0), "body": text}], "step": step, "keep_open": keep_open}));
        assert_eq!(answer["ok"], true, "{answer}");
        answer["step"].clone()
    };
    let step = write("M", &Value::Null, true);
    assert_eq!(write("Mi", &step, true), step);
    let failed = try_apply(&ws, json!({"changes": [{"do": "note.delete", "id": "weg"}], "step": step}));
    assert_eq!((error(&failed), ws.store().step(step.as_str().unwrap()).unwrap().state), ("not_found", State::Open), "typing can go on");
    write("Milch", &step, true);
    let end = try_apply(&ws, json!({"changes": [], "step": step}));
    assert_eq!((&end["step"], ws.store().step(step.as_str().unwrap()).unwrap().state), (&step, State::Kept));
    let late = try_apply(&ws, json!({"changes": [{"do": "note.delete", "id": id(&made, 0)}], "step": step}));
    assert_eq!(error(&late), "step_closed");
    let undone = read(ws.undo(step.as_str().unwrap().into()));
    assert_eq!(undone["undone"], json!([{"id": id(&made, 0), "kind": "note", "title": "Idee", "was": "changed"}]));
    assert_eq!(query(&ws, json!({"get": "note", "id": id(&made, 0)}))["note"]["body"], "");
    assert_eq!(try_apply(&ws, json!({"changes": []}))["step"], Value::Null, "nothing is different");
}

#[test]
fn only_a_step_of_the_person_can_be_gone_on_with() {
    let ws = room();
    for origin in [Origin::Agent, Origin::Import, Origin::System] {
        let step = ws.store().begin_step(origin, None, "").unwrap();
        let foreign = try_apply(&ws, json!({"changes": [{"do": "note.create", "folder_id": null, "title": "x"}], "step": step}));
        assert_eq!(error(&foreign), "not_yours");
    }
    assert_eq!(error(&try_apply(&ws, json!({"changes": [], "step": "nie"}))), "gone");
    assert_eq!(titles(&ws), [""; 0]);
}

#[test]
fn an_undo_can_be_taken_back_and_is_refused_after_a_later_change() {
    let ws = room();
    let made = apply(&ws, json!([{"do": "note.create", "folder_id": null, "title": "Idee"}]));
    let undone = read(ws.undo(made["step"].as_str().unwrap().into()));
    assert_eq!((&undone["changed"], &undone["lost"], &undone["not_undone"], titles(&ws).len()), (&json!(true), &json!([]), &json!([]), 0));
    assert_eq!(error(&read(ws.undo(made["step"].as_str().unwrap().into()))), "gone");
    assert_eq!(read(ws.undo(undone["step"].as_str().unwrap().into()))["undone"][0]["was"], "deleted");
    assert_eq!(titles(&ws), ["Idee"]);
    apply(&ws, json!([{"do": "note.update", "id": id(&made, 0), "title": "Plan"}]));
    let refused = read(ws.undo(made["step"].as_str().unwrap().into()));
    assert_eq!((error(&refused), &refused["rows"]), ("changed_since", &json!([{"kind": "note", "title": "Plan", "reason": "changed"}])));
}

fn entry(id: &str, kind: &str, title: &str) -> Value {
    json!({"id": id, "kind": kind, "title": title, "collection": "Einkauf", "created_at": 1_700_000_000_000i64})
}

#[test]
fn the_old_notes_and_items_come_in_once_and_stay() {
    let ws = room();
    let request = json!({"lang": "de", "entries": [entry("n", "NOTE", "Idee\nmehr"), entry("l", "LIST_ITEM", "Milch"), entry("r", "REMINDER", "Oma"), entry("leer", "NOTE", "")]});
    let import = || read(ws.import_legacy(request.to_string()));
    assert_eq!(import(), json!({"ok": true, "notes": 2, "list_items": 1}));
    assert_eq!(import(), json!({"ok": true, "notes": 0, "list_items": 0}));
    assert_eq!(titles(&ws), ["Idee", "Unbenannt"]);
    let inbox = query(&ws, json!({"get": "about"}))["inbox"].clone();
    assert_eq!(query(&ws, json!({"get": "folder", "id": inbox}))["path"], json!([{"id": inbox, "name": "Eingang"}]));
    let step = ws.store().latest_step(Origin::Import, 0, None).unwrap().unwrap();
    assert_eq!(step.state, State::Kept);
    assert_eq!(error(&read(ws.undo(step.id))), "imported");
    assert_eq!(titles(&ws).len(), 2);
}

#[test]
fn one_entry_that_cannot_be_read_keeps_all_of_them_out() {
    let ws = room();
    let refused = read(ws.import_legacy(json!({"lang": "de", "entries": [entry("n", "NOTE", "Idee"), {"id": "x", "kind": "NOTE"}]}).to_string()));
    assert_eq!((error(&refused), &refused["at"]), ("protocol", &json!("entries[1]")));
    let with_origin = read(ws.import_legacy(json!({"lang": "de", "entries": [], "origin": "user"}).to_string()));
    assert_eq!(error(&with_origin), "protocol");
    assert_eq!(titles(&ws), [""; 0]);
}

#[test]
fn about_names_the_library_and_no_inbox_before_there_is_one() {
    assert_eq!(query(&room(), json!({"get": "about"})), json!({"ok": true, "inbox": null, "sqlite": "3.46.0", "draft": null}));
}

/// Another process or a receiver keeps the file for longer than one attempt waits (five seconds), but not for two.
#[test]
fn a_change_waits_for_another_connection_and_is_tried_once_more() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path().to_str().unwrap().into(), Box::new(Heard::default())).unwrap();
    let other = iris_store::Workspace::open(dir.path()).unwrap();
    let step = other.begin_step(Origin::User, None, "").unwrap();
    let (begun, wait) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            other.edit(&step, |_| {
                begun.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(6500));
                Ok(())
            })
        });
        wait.recv().unwrap();
        apply(&ws, json!([{"do": "note.create", "folder_id": null, "title": "Idee"}]));
    });
    assert_eq!(titles(&ws), ["Idee"]);
}
