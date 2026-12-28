//! The file: opening, versions, settings, several connections.

use super::*;

#[test]
fn keeps_everything_across_reopening() {
    let f = fixture();
    let topic = f.new_topic();
    let old = f.concluded("Mathe", &topic);
    let running = f.begin();
    f.say(&running, "Hallo");
    let state = |f: &Fixture| {
        f.read(|r| Ok((r.topics()?, r.conversations(Some(&topic))?, r.running()?, r.page(Scope::Everything, true, None, 9)?))).unwrap()
    };
    let before = state(&f);
    let Fixture { history, now, dir } = f;
    drop(history);
    assert!(!dir.path().join("history.db-wal").exists(), "the last one to close leaves one file");
    let f = Fixture { history: open(&dir, &now), now, dir };
    assert_eq!(state(&f), before);
    assert_eq!((before.1[0].id.as_str(), before.2.unwrap().id), (old.as_str(), running));
}

/// A file as version 1 wrote it: what is in it stays, and what is new in version 2 is empty.
#[test]
fn a_file_of_version_1_is_taken_over() {
    let dir = tempfile::tempdir().unwrap();
    {
        let old = Connection::open(dir.path().join(FILE)).unwrap();
        old.execute_batch(include_str!("../schema_v1.sql")).unwrap();
        old.execute_batch(
            "INSERT INTO conversation(id, started_at) VALUES ('c', 1);
             INSERT INTO message(id, conversation_id, seq, at, role, source, text, shown, state) VALUES ('m', 'c', 1, 2, 'user', 'person', 'Hallo', 1, 'complete');
             PRAGMA user_version = 1;",
        )
        .unwrap();
    }
    let history = History::open(dir.path()).unwrap();
    let said = history.read(|r| r.message("m")).unwrap().content;
    assert_eq!((said.text.as_str(), said.answers, said.local, said.marks.len()), ("Hallo", None, false, 0));
    // what nobody answered is read by no model
    assert!(history.read(|r| r.told("c", i64::MAX, 9)).unwrap().is_empty());
    assert_eq!(history.read(|r| r.page(Scope::Everything, false, None, 9)).unwrap().messages.len(), 1);
}

#[test]
fn lies_beside_the_workspace_with_the_same_settings() {
    let f = fixture();
    let _workspace = crate::Workspace::open(f.dir.path()).unwrap();
    f.begin();
    let inner = f.lock();
    let pragma = |name: &str| inner.conn.pragma_query_value(None, name, |r| r.get::<_, i64>(0)).unwrap();
    // full, on, on, in memory
    let settings = ["synchronous", "foreign_keys", "secure_delete", "temp_store", "user_version"].map(pragma);
    assert_eq!(settings, [2, 1, 1, 2, 4]);
    assert_eq!(inner.conn.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0)).unwrap(), "wal");
}

/// With what its last user left in the write-ahead log, too: moving that into the file would be a change.
#[test]
fn leaves_a_file_of_an_unknown_version_alone() {
    for version in [5, -1] {
        let f = fixture();
        let id = f.begin();
        f.say(&id, "Hallo");
        f.raw().pragma_update(None, "user_version", version).unwrap();
        // a copy, as if the app had been killed: closing would empty the log
        let dir = tempfile::tempdir().unwrap();
        for name in [FILE, "history.db-wal"] {
            std::fs::copy(f.dir.path().join(name), dir.path().join(name)).unwrap();
        }
        let files = || [FILE, "history.db-wal"].map(|name| std::fs::read(dir.path().join(name)).unwrap());
        let before = files();
        assert!(!before[1].is_empty());
        match History::open(dir.path()).err() {
            Some(Error::UnknownVersion { found, known: 4 }) => assert_eq!(found, version),
            other => panic!("{other:?}"),
        }
        assert!(files() == before, "version {version}");
    }
}

#[test]
fn in_memory_nothing_is_written() {
    let history = History::in_memory().unwrap();
    let id = history.write(|w| w.begin()).unwrap().id;
    let said = history.write(|w| w.add(&id, &Content::person("Hallo"))).unwrap();
    history.write(|w| w.forget_message(&said.id)).unwrap();
    assert!(history.read(|r| r.page(Scope::Everything, true, None, 9)).unwrap().messages.is_empty());
    let file: String = history.lock().conn.query_row("SELECT file FROM pragma_database_list", [], |r| r.get(0)).unwrap();
    assert_eq!(file, "");
}

/// The chat and the assistant's window in the same conversation, while the chat reads page by page.
#[test]
fn two_windows_write_at_once() {
    let f = fixture();
    let id = f.begin();
    for n in 0..50 {
        f.say(&id, &format!("vorher {n}"));
    }
    std::thread::scope(|s| {
        for window in ["Chat", "Fenster"] {
            let (path, id) = (f.dir.path(), &id);
            s.spawn(move || {
                let history = History::open(path).unwrap();
                for n in 0..40 {
                    // question and answer land together
                    history
                        .write(|w| {
                            w.add(id, &Content::person(format!("{window} {n}")))?;
                            w.add(id, &Content::model(format!("Antwort {window} {n}"), false))
                        })
                        .unwrap();
                }
            });
        }
        let reader = History::open(f.dir.path()).unwrap();
        for _ in 0..20 {
            let mut before = None;
            let mut seen = Vec::new();
            loop {
                let page = reader.read(|r| r.page(Scope::Conversation(&id), false, before, 7)).unwrap();
                seen.splice(0..0, page.messages.iter().map(|m| m.seq));
                before = page.earlier;
                if before.is_none() {
                    break;
                }
            }
            assert_eq!(seen, (1..=seen.len() as i64).collect::<Vec<_>>(), "a gap or a message twice");
        }
    });
    let texts = f.texts(Scope::Conversation(&id));
    assert_eq!(texts.len(), 50 + 160);
    for (n, text) in texts.iter().enumerate().skip(50).step_by(2) {
        assert_eq!(texts[n + 1], format!("Antwort {text}"));
    }
    assert_sound(&f.raw());
}

#[test]
fn several_can_create_the_file_at_once() {
    let dir = tempfile::tempdir().unwrap();
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| History::open(dir.path()).unwrap().write(|w| w.begin()).unwrap());
        }
    });
    let history = History::open(dir.path()).unwrap();
    // each ended the one before, in which nothing was said
    assert_eq!(history.read(|r| r.conversations(None)).unwrap().len(), 1);
    assert!(history.read(|r| r.running()).unwrap().is_some());
}

/// A file as version 2 left it, with a conversation that goes on and one that was summed up.
#[test]
fn a_file_of_version_2_keeps_its_conversations() {
    let dir = tempfile::tempdir().unwrap();
    let old = Connection::open(dir.path().join(FILE)).unwrap();
    old.execute_batch(include_str!("../schema_v1.sql")).unwrap();
    old.execute_batch(include_str!("../schema_v2.sql")).unwrap();
    old.execute_batch(
        "INSERT INTO topic(id, title, summary, last_active_at) VALUES ('t', 'Matheklausur', 'Übt Brüche', 1);
         INSERT INTO conversation(id, topic_id, started_at, ended_at, summary, receiver, processed) VALUES ('c', 't', 1, 1, 'Brüche', 'venice', 'done');
         INSERT INTO conversation(id, started_at) VALUES ('d', 2);
         INSERT INTO message(id, conversation_id, seq, at, role, source, text, shown, state) VALUES ('m', 'c', 1, 1, 'user', 'person', 'Brüche üben', 1, 'complete');
         INSERT INTO message(id, conversation_id, seq, at, role, source, text, shown, state) VALUES ('n', 'd', 1, 2, 'user', 'person', 'Hallo', 1, 'complete');
         PRAGMA user_version = 2;",
    )
    .unwrap();
    drop(old);
    let history = History::open(dir.path()).unwrap().with_clock(|| 3);
    let texts = history.read(|r| r.page(Scope::Everything, true, None, 9)).unwrap().messages.into_iter().map(|m| m.content.text);
    assert!(texts.eq(["Brüche üben", "Hallo"]));
    assert_eq!(history.read(|r| r.taken_up()).unwrap(), None);
    let taken = history.write(|w| w.take_up_asked("d", "t", "venice")).unwrap();
    assert_eq!((taken.conversation.as_str(), taken.topic.title.as_deref()), ("d", Some("Matheklausur")));
    history.write(|w| w.take_back()).unwrap();
    assert_eq!(history.read(|r| r.conversation("d")).unwrap().topic, None);
    drop(history);
    assert_sound(&Connection::open(dir.path().join(FILE)).unwrap());
}

/// A file as version 3 left it: its answers count as heard to their end.
#[test]
fn a_file_of_version_3_keeps_its_answers() {
    let dir = tempfile::tempdir().unwrap();
    let old = Connection::open(dir.path().join(FILE)).unwrap();
    old.execute_batch(include_str!("../schema_v1.sql")).unwrap();
    old.execute_batch(include_str!("../schema_v2.sql")).unwrap();
    old.execute_batch(include_str!("../schema_v3.sql")).unwrap();
    old.execute_batch(
        "INSERT INTO conversation(id, started_at) VALUES ('c', 1);
         INSERT INTO message(id, conversation_id, seq, at, role, source, text, shown, state) VALUES ('m', 'c', 1, 1, 'user', 'person', 'Was steht an?', 1, 'complete');
         INSERT INTO message(id, conversation_id, seq, at, role, source, text, shown, state, answers) VALUES ('n', 'c', 2, 2, 'assistant', 'model', 'Montag Sport.', 1, 'complete', 1);
         PRAGMA user_version = 3;",
    )
    .unwrap();
    drop(old);
    let history = History::open(dir.path()).unwrap().with_clock(|| 3);
    assert_eq!(history.read(|r| r.message("n")).unwrap().heard, None);
    history.write(|w| w.heard(2, 6)).unwrap();
    assert_eq!(history.read(|r| r.message("n")).unwrap().heard, Some(6));
    // only an answer can be interrupted
    for place in [1, 9] {
        assert!(history.write(|w| w.heard(place, 1)).is_err(), "{place}");
    }
    drop(history);
    assert_sound(&Connection::open(dir.path().join(FILE)).unwrap());
}
