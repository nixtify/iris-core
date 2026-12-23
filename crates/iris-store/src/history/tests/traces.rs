//! What was deleted is gone from the bytes of the file, its log and its search index.

use super::*;
use std::collections::HashSet;

/// Three characters that no other text here contains. The index keeps pieces of three characters, the first of them
/// shortened, so its last two are what one can look for in both.
fn mark(n: u32) -> String {
    (0..3).map(|i| char::from_u32(0x4e00 + n * 3 + i).unwrap()).collect()
}

/// The marks among the bytes.
fn marks(bytes: &[u8]) -> HashSet<u32> {
    let mut found = HashSet::new();
    for window in bytes.windows(6).filter(|w| w[0] >= 0xe4) {
        let Ok(text) = std::str::from_utf8(window) else { continue };
        let codes: Vec<u32> = text.chars().filter_map(|c| (c as u32).checked_sub(0x4e00)).collect();
        if codes.len() == 2 && codes[0] % 3 == 1 && codes[1] == codes[0] + 1 {
            found.insert(codes[0] / 3);
        }
    }
    found
}

/// A small generator of its own, so that a failure can be repeated.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % u64::from(sides)) as u32
    }
}

/// Messages of every length come and go in every order. After each deletion exactly the marks of what is still there are
/// on the disk. Among many others single ones are taken out of the index, among few it is built anew.
#[test]
fn whatever_is_deleted_leaves_no_trace() {
    for seed in 1..=6 {
        let f = fixture();
        let mut dice = Dice(seed);
        let mut there: Vec<(u32, String)> = Vec::new();
        let mut next = 0;
        let id = f.begin();
        f.write(|w| (0..seed % 2 * 700).try_for_each(|n| w.add(&id, &Content::person(format!("Füllung {n}"))).map(drop))).unwrap();
        for round in 0..60 {
            f.write(|w| {
                for _ in 0..dice.roll(8) {
                    // some are longer than a page of the file
                    let filling = "Wort ".repeat([0, 3, 40, 900, 3_000][dice.roll(5) as usize]);
                    let text = format!("{filling}{}{filling}", mark(next));
                    let content = if dice.roll(4) == 0 { Content::tool("weather.show", json!(text)) } else { Content::person(text) };
                    there.push((next, w.add(&id, &content)?.id));
                    next += 1;
                }
                Ok(())
            })
            .unwrap();
            if there.is_empty() {
                continue;
            }
            f.write(|w| {
                for _ in 0..=dice.roll(6).min(there.len() as u32 - 1) {
                    let (_, gone) = there.swap_remove(dice.roll(there.len() as u32) as usize);
                    w.forget_message(&gone)?;
                }
                Ok(())
            })
            .unwrap();
            let expected: HashSet<u32> = there.iter().map(|(n, _)| *n).collect();
            assert_eq!(marks(&f.bytes()), expected, "seed {seed}, round {round}");
        }
        assert_sound(&f.raw());
    }
}

#[test]
fn a_summary_and_a_title_leave_no_trace() {
    let f = fixture();
    let topic = f.new_topic();
    let id = f.begin();
    let said = f.say(&id, "Hallo");
    f.say(&id, "Noch was");
    f.write(|w| {
        w.end()?;
        let seen = w.conversation(&id)?;
        w.conclude(&seen, &Digest { summary: &mark(1), topic: Some(TopicDigest { id: &topic, title: &mark(2), summary: &mark(3) }) })
    })
    .unwrap();
    assert_eq!(marks(&f.bytes()), HashSet::from([1, 2, 3]));
    f.write(|w| w.forget_message(&said.id)).unwrap();
    assert!(marks(&f.bytes()).is_empty());
}

/// Somebody reads for so long that the log cannot be emptied. The deletion counts all the same, and its traces go with the
/// next change.
#[test]
fn traces_that_could_not_go_at_once_go_later() {
    let f = fixture();
    let id = f.begin();
    let said = f.say(&id, &mark(1));
    let reader = f.raw();
    reader.execute_batch("BEGIN; SELECT * FROM message;").unwrap();
    f.write(|w| w.forget_message(&said.id)).unwrap();
    assert!(f.texts(Scope::Everything).is_empty());
    assert!(f.has_traces() && !marks(&f.bytes()).is_empty(), "nothing was in the way");
    // nobody but who deletes waits for the reader
    let start = std::time::Instant::now();
    f.say(&id, "weiter");
    assert!(start.elapsed() < std::time::Duration::from_secs(2));
    reader.execute_batch("COMMIT").unwrap();
    f.say(&id, "und weiter");
    assert!(!f.has_traces() && marks(&f.bytes()).is_empty());
}

/// The app died right after a deletion: its text is still in the free parts of the file, and a mark says so.
#[test]
fn opening_clears_up_after_a_deletion_that_was_cut_short() {
    let f = fixture();
    let id = f.begin();
    f.say(&id, &mark(1));
    f.say(&id, &mark(2));
    let raw = f.raw();
    raw.execute_batch("PRAGMA secure_delete = OFF; DELETE FROM message_fts WHERE rowid = 1; DELETE FROM message WHERE place = 1; PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    assert_eq!(marks(&f.bytes()), HashSet::from([1, 2]));
    // without the mark nobody looks, or every start would rewrite the file
    drop(History::open(f.dir.path()).unwrap());
    assert_eq!(marks(&f.bytes()), HashSet::from([1, 2]));
    raw.execute_batch("INSERT INTO traces DEFAULT VALUES").unwrap();
    assert!(!History::open(f.dir.path()).unwrap().has_traces());
    assert_eq!(marks(&f.bytes()), HashSet::from([2]));
    let left: i64 = raw.query_row("SELECT count(*) FROM traces", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0);
}
