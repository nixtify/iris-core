//! 1,000 made-up lives of a timer sequence: the user handles it, the phone rings, on time or late, the clock is set and
//! the phone restarts. Whatever happens, the phone has at most one alert for it, that alert fits what is stored, and no
//! step is signalled twice unless the user went back to it.

use iris_core::{Capability, Engine, Entry, EntryKind, Host, HostError, MemoryStore, Store};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

const START: i64 = 1_795_006_800_000;

/// A phone that keeps one alert for each entry, as Android does.
#[derive(Default)]
struct Phone {
    now: Mutex<i64>,
    alerts: Mutex<HashMap<String, i64>>,
}

impl Host for Phone {
    fn now_ms(&self) -> i64 {
        *self.now.lock().unwrap()
    }
    fn zone(&self) -> String {
        "Europe/Berlin".into()
    }
    fn has(&self, _capability: Capability) -> bool {
        true
    }
    fn schedule(&self, entry: &Entry) -> Result<(), HostError> {
        let mut alerts = self.alerts.lock().unwrap();
        // a paused timer is only shown
        match entry.due_at.filter(|_| entry.remaining_ms == 0) {
            Some(due) => alerts.insert(entry.id.clone(), due),
            None => alerts.remove(&entry.id),
        };
        Ok(())
    }
    fn unschedule(&self, id: &str) {
        self.alerts.lock().unwrap().remove(id);
    }
}

/// A small generator of its own (xorshift), so every run plays the same lives.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

struct Life {
    phone: Arc<Phone>,
    store: Arc<MemoryStore>,
    engine: Engine,
}

impl Life {
    fn call(&mut self, action: &str, args: Value) -> Value {
        self.engine.execute(action, args.as_object().unwrap(), "de", true).tool_result()
    }

    fn timer(&self) -> Option<Entry> {
        self.store.all(Some(EntryKind::Timer)).pop()
    }

    /// The storage is all that is left: the engine forgets what it could take back, and every alert is planned again.
    /// (A new engine would do the same, but building thousands of them takes minutes.)
    fn restart(&mut self) {
        let ttl = std::mem::replace(&mut self.engine.undo_ttl_ms, i64::MIN);
        assert_eq!(self.call("entry.undo", json!({}))["error"], "nothing_to_undo");
        self.engine.undo_ttl_ms = ttl;
        self.phone.alerts.lock().unwrap().clear();
        for timer in self.store.all(None).iter().filter(|t| t.due_at.is_some()) {
            self.phone.schedule(timer).unwrap();
        }
    }

    /// The alert whose time has come, if any. Returns the step it was for.
    fn ring(&mut self) -> Option<u32> {
        let now = self.phone.now_ms();
        let due = self.phone.alerts.lock().unwrap().iter().find(|(_, due)| **due <= now).map(|(id, _)| id.clone())?;
        self.phone.alerts.lock().unwrap().remove(&due);
        let at = self.store.get(&due).unwrap().sequence.unwrap().at;
        self.engine.fired(&due);
        Some(at)
    }

    fn check(&self, story: &[String]) {
        let alerts = self.phone.alerts.lock().unwrap();
        let want: HashMap<String, i64> = self.timer().into_iter().filter(|t| t.remaining_ms == 0).filter_map(|t| Some((t.id, t.due_at?))).collect();
        assert_eq!(*alerts, want, "{story:#?}");
    }
}

fn steps(dice: &mut Dice) -> (Value, u64) {
    let steps: Vec<Value> = (0..2 + dice.below(4)).map(|_| json!({"seconds": 10 + dice.below(300), "wait": dice.below(4) == 0})).collect();
    let rounds = 1 + dice.below(4);
    let all = steps.len() as u64 * rounds;
    (json!({"steps": steps, "rounds": rounds}), all)
}

#[test]
fn a_thousand_lives_of_a_sequence() {
    let (mut signals, mut refused_undo, mut ended) = (0, 0, 0);
    let (phone, store) = (Arc::new(Phone::default()), Arc::new(MemoryStore::new()));
    let engine = iris_skills::engine(phone.clone(), store.clone()).unwrap();
    let mut life = Life { phone, store, engine };
    for seed in 1..=1000u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        *life.phone.now.lock().unwrap() = START;
        if let Some(left) = life.timer() {
            life.store.delete(&left.id);
            life.phone.unschedule(&left.id);
        }
        // the clock is back at the start, so the changes of the last life would not be old
        life.restart();
        let (args, all) = steps(&mut dice);
        let mut story = vec![format!("seed {seed}: {args}")];
        assert_eq!(life.call("timer.sequence", args)["ok"], true);
        life.check(&story);
        let mut signalled = HashSet::new();
        for _ in 0..30 {
            let Some(timer) = life.timer() else { break };
            let at = timer.sequence.as_ref().unwrap().at;
            assert!(u64::from(at) < all, "{story:#?}");
            let what = match dice.below(12) {
                0 => ("pause", life.call("timer.pause", json!({}))),
                1 | 2 => ("resume", life.call("timer.resume", json!({}))),
                3 => ("skip", life.call("timer.skip", json!({}))),
                4 => {
                    // the step may end once more
                    signalled.remove(&at);
                    ("extend", life.call("timer.extend", json!({"seconds": 1 + dice.below(120)})))
                }
                5 => {
                    let before = life.timer();
                    let undone = life.call("entry.undo", json!({}));
                    if undone["error"] == "moved_on" {
                        refused_undo += 1;
                        assert_eq!(life.timer(), before, "{story:#?}");
                    } else if let Some(now) = life.timer().filter(|_| undone["ok"] == true) {
                        // the user went back: that step and what follows it may ring again
                        let back = now.sequence.unwrap().at;
                        signalled.retain(|s| *s < back);
                        assert!(now.remaining_ms > 0 || now.due_at.is_none_or(|due| due > life.phone.now_ms()), "{story:#?}");
                    }
                    ("undo", undone)
                }
                6 => {
                    life.restart();
                    ("restart", Value::Null)
                }
                7 => {
                    // the clock is set by up to an hour, forwards or back
                    let by = (dice.below(7_200) as i64 - 3_600) * 1000;
                    *life.phone.now.lock().unwrap() += by;
                    ("clock", json!(by))
                }
                _ => {
                    // time passes, and what is due rings, sometimes long after
                    let by = dice.below(400) as i64 * 1000;
                    *life.phone.now.lock().unwrap() += by;
                    ("later", json!(by))
                }
            };
            story.push(format!("{} {}", what.0, what.1));
            // the phone may be off for a while: then nothing rings yet
            if dice.below(5) > 0 {
                if let Some(at) = life.ring() {
                    signals += 1;
                    story.push(format!("rings for step {at}"));
                    assert!(signalled.insert(at), "step {at} was signalled twice: {story:#?}");
                    // steps that passed while the phone was off are never signalled any more
                    let now = life.timer().map_or(all as u32, |t| t.sequence.unwrap().at);
                    signalled.extend(at..now);
                    ended += u32::from(life.timer().is_none());
                }
                assert!(life.phone.alerts.lock().unwrap().values().all(|due| *due > life.phone.now_ms()), "{story:#?}");
            }
            life.check(&story);
        }
    }
    // the lives were long enough to prove something
    assert!(signals > 1000 && refused_undo > 50 && ended > 100, "{signals} {refused_undo} {ended}");
}
