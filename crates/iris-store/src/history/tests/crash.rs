//! The app dies: a real process that aborts, at every place that writes.

use super::*;
use std::path::Path;
use std::process::Command;

const DIR: &str = "IRIS_HISTORY_CRASH_DIR";
const PLACE: &str = "IRIS_HISTORY_CRASH_PLACE";

type Change = fn(&mut Writer, &Ids) -> Result<()>;

struct Ids {
    topic: String,
    ended: String,
    running: String,
    message: String,
}

impl Ids {
    fn of(r: &Reader) -> Result<Self> {
        let topic = r.topics()?.remove(0).id;
        let ended = r.conversations(Some(&topic))?.remove(0).id;
        let message = r.page(Scope::Conversation(&ended), true, None, 9)?.messages.remove(0).id;
        Ok(Self { topic, ended, running: r.running()?.unwrap().id, message })
    }
}

/// Every function of [`Writer`] that changes something.
const PLACES: [(&str, Change); 15] = [
    ("add", |w, ids| w.add(&ids.running, &Content::person("neu")).map(drop)),
    ("add late", |w, ids| w.add(&ids.ended, &Content::model("neu", true)).map(drop)),
    ("begin", |w, _| w.begin().map(drop)),
    ("end", |w, _| w.end()),
    ("send_to", |w, ids| w.send_to(&ids.running, "venice")),
    ("new_topic", |w, _| w.new_topic().map(drop)),
    ("rename_topic", |w, ids| w.rename_topic(&ids.topic, "neu")),
    ("pin_topic", |w, ids| w.pin_topic(&ids.topic, true)),
    ("archive_topic", |w, ids| w.archive_topic(&ids.topic, true)),
    ("file", |w, ids| w.file(&ids.ended, None)),
    ("conclude", |w, ids| {
        w.end()?;
        conclude(w, &ids.running, &ids.topic)
    }),
    ("give_up", |w, ids| w.give_up(&ids.ended)),
    ("forget_message", |w, ids| w.forget_message(&ids.message)),
    ("forget_conversation", |w, ids| w.forget_conversation(&ids.ended)),
    ("forget_everything", |w, _| w.forget_everything()),
];

/// Every row, except the ids and numbers a change makes up.
fn picture(dir: &Path) -> Vec<String> {
    let raw = Connection::open(dir.join(FILE)).unwrap();
    assert_sound(&raw);
    let mut rows = Vec::new();
    for sql in [
        "SELECT format('%s|%s|%s|%s|%s|%s', title, named_by_user, summary, pinned, archived, last_active_at) FROM topic ORDER BY rowid",
        "SELECT format('%s|%s|%s|%s|%s|%s|%s', topic_id IS NULL, started_at, ended_at, summary, receiver, processed, revision) FROM conversation ORDER BY rowid",
        "SELECT format('%s|%s|%s|%s', place, seq, at, text) FROM message ORDER BY place",
    ] {
        let mut stmt = raw.prepare(sql).unwrap();
        rows.extend(stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|r| r.unwrap()));
    }
    rows
}

/// The process that dies; started by the test below, on its own it does nothing.
#[test]
fn victim() {
    let (Some(dir), Ok(place)) = (std::env::var_os(DIR), std::env::var(PLACE)) else { return };
    let (when, name) = place.split_once(' ').unwrap();
    let change = PLACES.iter().find(|(n, _)| *n == name).unwrap().1;
    let history = History::open(dir.as_ref()).unwrap().with_clock(|| START + 1_000);
    // so that the change reaches the disk before it is complete
    history.lock().conn.pragma_update(None, "cache_size", 1).unwrap();
    let ids = history.read(Ids::of).unwrap();
    // somebody reads, so that the log cannot be emptied after the change
    let reader = Connection::open(Path::new(&dir).join(FILE)).unwrap();
    reader.execute_batch("BEGIN; SELECT * FROM message;").unwrap();
    let die = || {
        eprintln!("dying");
        std::process::abort();
    };
    history
        .write(|w| {
            change(w, &ids)?;
            if when == "before" {
                die();
            }
            Ok(())
        })
        .unwrap();
    die();
}

fn copy(from: &Path, to: &Path) {
    std::fs::copy(from.join(FILE), to.join(FILE)).unwrap();
}

#[test]
fn a_crash_leaves_whole_changes_wherever_it_strikes() {
    let f = fixture();
    let topic = f.new_topic();
    f.concluded("Geheimnis", &topic);
    let running = f.begin();
    f.say(&running, "Hallo");
    let ids = f.read(Ids::of).unwrap();
    let Fixture { history, dir: start, .. } = f;
    drop(history);
    let before = picture(start.path());

    std::thread::scope(|s| {
        for (name, change) in PLACES {
            let (start, before, ids) = (&start, &before, &ids);
            s.spawn(move || {
                let done = tempfile::tempdir().unwrap();
                copy(start.path(), done.path());
                History::open(done.path()).unwrap().with_clock(|| START + 1_000).write(|w| change(w, ids)).unwrap();
                let after = picture(done.path());
                assert_ne!(&after, before, "{name} changes nothing");
                for (when, expected) in [("before", before), ("after", &after)] {
                    let dir = tempfile::tempdir().unwrap();
                    copy(start.path(), dir.path());
                    let victim = ["--exact", "history::tests::crash::victim", "--nocapture"];
                    let place = format!("{when} {name}");
                    let out = Command::new(std::env::current_exe().unwrap()).args(victim).env(DIR, dir.path()).env(PLACE, &place).output().unwrap();
                    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("dying"), "{place}: {out:?}");
                    let log = std::fs::metadata(dir.path().join("history.db-wal")).unwrap().len();
                    // a change of one small row waits in memory for its end
                    let small = when == "before" && !(name.starts_with("add") || name.starts_with("forget"));
                    assert!(log > 0 || small, "{place}: nothing of the change is on the disk");
                    // opening alone clears what the dead one could not
                    let history = History::open(dir.path()).unwrap();
                    assert!(!history.has_traces(), "{place}");
                    let bytes = [FILE, "history.db-wal"].map(|name| std::fs::read(dir.path().join(name)).unwrap()).concat();
                    let kept = expected.iter().any(|row| row.contains("Geheimnis"));
                    assert_eq!(bytes.windows(9).any(|w| w == b"Geheimnis"), kept, "{place}");
                    assert_eq!(&picture(dir.path()), expected, "{place}");
                    drop(history);
                }
            });
        }
    });
}
