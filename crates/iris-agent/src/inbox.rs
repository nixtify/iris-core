//! What the user says while a turn runs: a sentence that still counts in it, or "stop". It comes from another thread than
//! the one the turn runs on, and nobody ever waits here for the turn. A sentence that was taken in is answered in this
//! turn or, when that fails, given back ([`Inbox::end`]): it never gets lost, and it is never read twice.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};

/// Most sentences that wait for the model's next round.
const MAX_WAITING: usize = 5;
/// Longest sentence, in bytes. What is longer is a request of its own.
const MAX_BYTES: usize = 8 * 1024;

const DE: &str = include_str!("../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../lang/agent/en.toml");

#[derive(Deserialize)]
struct Words {
    interject: Interject,
}

/// `[interject]` in `lang/agent/<code>.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Interject {
    /// What the model reads beside the first call that was not carried out because the user said something.
    pub interrupted: String,
    /// What the model is asked after a stop.
    pub stopped: String,
    /// A sentence of nothing but these stops the turn.
    stop: Vec<String>,
}

pub(crate) fn words(lang: &str) -> &'static Interject {
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| HashMap::from([("de", toml::from_str(DE).expect("lang/agent/de.toml is valid")), ("en", toml::from_str(EN).expect("lang/agent/en.toml is valid"))]));
    &all.get(lang).unwrap_or_else(|| &all["en"]).interject
}

/// The line into one turn. Every clone leads to the same.
#[derive(Clone, Default)]
pub struct Inbox(Arc<Shared>);

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    phase: Phase,
    /// The language of the turn: its words stop it.
    lang: String,
    /// Not read by the model yet.
    waiting: Vec<String>,
    /// Sent to the model, which has neither answered in words nor changed anything for them since.
    sent: Vec<String>,
    /// A sentence was taken into this turn.
    took: bool,
    stops: usize,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Phase {
    /// The turn waits for another one or is being prepared. It can be stopped, but takes nothing in.
    #[default]
    Before,
    Open,
    /// It has its end, whatever is said from now on.
    Closed,
}

/// Whether a turn may end now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// It is closed: nothing more comes in.
    Now,
    /// The user has said something that the model has not read.
    Spoken,
    Stopped,
}

/// What became of a sentence that the user said into a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// It belongs to the turn.
    Taken,
    /// It was nothing but a word that stops: the same as [`Inbox::stop`].
    Stops,
    /// It has to be a request of its own.
    Refused,
}

impl Inbox {
    fn state(&self) -> MutexGuard<'_, State> {
        // plain values, never left half changed when a thread panics
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The user says `text` while the turn runs. It is refused when the turn has not begun, is over or was stopped, and
    /// when the sentence is empty, too long or one too many.
    pub fn say(&self, text: &str) -> Said {
        let text = text.trim();
        let mut state = self.state();
        if state.phase != Phase::Open || text.is_empty() || text.len() > MAX_BYTES {
            return Said::Refused;
        }
        if only_stops(text, &state.lang) {
            state.stops += 1;
            self.0.changed.notify_all();
            return Said::Stops;
        }
        if state.stops > 0 || state.waiting.len() == MAX_WAITING {
            return Said::Refused;
        }
        state.waiting.push(text.to_string());
        state.took = true;
        Said::Taken
    }

    /// The user stops the turn: what is being done is finished, nothing new begins. A second stop also ends the sentence in
    /// which the model says how far it got. False: the turn has its end already.
    pub fn stop(&self) -> bool {
        let mut state = self.state();
        if state.phase == Phase::Closed {
            return false;
        }
        state.stops += 1;
        self.0.changed.notify_all();
        true
    }

    /// Whether a sentence was ever taken into the turn.
    pub fn took(&self) -> bool {
        self.state().took
    }

    /// For a call that ends without the tool loop: from here on it takes no stop any more. False: the user has stopped
    /// it, and it has to end as stopped.
    pub fn close_unless_stopped(&self) -> bool {
        let mut state = self.state();
        if state.stops == 0 {
            state.phase = Phase::Closed;
        }
        state.stops == 0
    }

    /// Whether both lead into the same turn.
    pub fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub fn stopped(&self) -> bool {
        self.stops(1)
    }

    /// Whether the user has stopped at least `times` times.
    pub(crate) fn stops(&self, times: usize) -> bool {
        self.state().stops >= times
    }

    /// Waits until `ready` or until the user stops the turn. Whoever makes it ready calls [`Inbox::nudge`]. `ready` must
    /// not use the inbox.
    pub fn wait_until(&self, ready: impl Fn() -> bool) {
        let waited = self.0.changed.wait_while(self.state(), |state| state.stops == 0 && !ready());
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }

    pub fn nudge(&self) {
        // with the lock, so that nobody misses it between looking and waiting
        let _state = self.state();
        self.0.changed.notify_all();
    }

    /// From here on sentences belong to the turn, which speaks `lang`.
    pub(crate) fn open(&self, lang: &str) {
        let mut state = self.state();
        state.phase = Phase::Open;
        state.lang = lang.to_string();
    }

    /// Whether the user has said something that the model has not read.
    pub(crate) fn spoken(&self) -> bool {
        !self.state().waiting.is_empty()
    }

    /// Closes the inbox, unless something is in it. Looking and closing are one step, so no sentence comes in between.
    pub(crate) fn close(&self) -> End {
        let mut state = self.state();
        if state.stops > 0 {
            End::Stopped
        } else if state.waiting.is_empty() {
            state.phase = Phase::Closed;
            End::Now
        } else {
            End::Spoken
        }
    }

    /// Closes the inbox when there is no round left to read what is in it: [`Inbox::end`] gives that back.
    pub(crate) fn shut(&self) {
        self.state().phase = Phase::Closed;
    }

    /// The sentences that go to the model now.
    pub(crate) fn take(&self) -> Vec<String> {
        let mut state = self.state();
        let taken = std::mem::take(&mut state.waiting);
        state.sent.extend(taken.iter().cloned());
        taken
    }

    /// The model has answered what it was sent: in words, with a question, or by changing something.
    pub(crate) fn answered(&self) {
        self.state().sent.clear();
    }

    /// The turn is over. Returns the sentences that were taken in and that no reply came to; none after a stop, which ends
    /// them too.
    pub fn end(&self) -> Vec<String> {
        let mut state = self.state();
        state.phase = Phase::Closed;
        let mut left = std::mem::take(&mut state.sent);
        left.append(&mut state.waiting);
        if state.stops > 0 { Vec::new() } else { left }
    }
}

/// Whether `text` holds nothing but words that stop: "Stopp!", "Stopp, hör auf".
fn only_stops(text: &str, lang: &str) -> bool {
    let split = |text: &str| -> Vec<String> { text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect() };
    let said = split(text);
    let mut rest = &said[..];
    while !rest.is_empty() {
        let phrases = words(lang).stop.iter().map(|phrase| split(phrase));
        let Some(longest) = phrases.filter(|phrase| rest.starts_with(phrase)).map(|phrase| phrase.len()).max() else { return false };
        rest = &rest[longest..];
    }
    !said.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn open() -> Inbox {
        let inbox = Inbox::default();
        inbox.open("de");
        inbox
    }

    #[test]
    fn only_a_sentence_of_nothing_else_stops() {
        for (lang, stops) in [("de", ["Stopp", "stopp!", "Stop.", "Hör auf", "Stopp, hör auf!", "STOPP STOPP"]), ("en", ["Stop", "stop it", "Stop, stop!", "Cancel", "Cancel that.", "STOP"])] {
            for text in stops {
                assert!(only_stops(text, lang), "{text}");
            }
        }
        for text in ["Stopp den Timer", "Hör auf damit den Wecker zu stellen", "Nein, lieber Donnerstag", "Stoppuhr", "auf", "!", ""] {
            assert!(!only_stops(text, "de"), "{text}");
        }
        assert!(!only_stops("Stop the music", "en"));
    }

    #[test]
    fn it_takes_five_sentences_while_the_turn_runs() {
        let inbox = Inbox::default();
        assert_eq!(inbox.say("zu früh"), Said::Refused);
        inbox.open("de");
        assert_eq!((inbox.say("  "), inbox.say(&"x".repeat(MAX_BYTES + 1))), (Said::Refused, Said::Refused));
        assert!((0..MAX_WAITING).all(|i| inbox.say(&format!(" Satz {i} ")) == Said::Taken));
        assert_eq!(inbox.say("einer zu viel"), Said::Refused);
        assert_eq!(inbox.close(), End::Spoken);
        assert_eq!(inbox.take().first().map(String::as_str), Some("Satz 0"));
        assert_eq!(inbox.say("jetzt wieder"), Said::Taken);
        inbox.take();
        assert_eq!(inbox.close(), End::Now);
        assert!(inbox.say("zu spät") == Said::Refused && !inbox.stop());
    }

    #[test]
    fn what_no_reply_came_to_is_given_back() {
        let inbox = open();
        inbox.say("eins");
        inbox.take();
        inbox.answered();
        inbox.say("zwei");
        inbox.take();
        inbox.say("drei");
        assert_eq!(inbox.end(), ["zwei", "drei"]);
        assert_eq!(inbox.end(), Vec::<String>::new());

        let stopped = open();
        stopped.say("eins");
        assert!(stopped.say("Stopp") == Said::Stops && stopped.stopped() && stopped.say("zwei") == Said::Refused);
        assert!(!stopped.stops(2) && stopped.say("Stopp!") == Said::Stops && stopped.stops(2));
        assert_eq!((stopped.close(), stopped.end()), (End::Stopped, vec![]));
    }

    #[test]
    fn a_stop_ends_the_waiting() {
        let inbox = open();
        thread::scope(|scope| {
            let waits = scope.spawn(|| inbox.wait_until(|| false));
            assert!(inbox.stop());
            waits.join().unwrap();
        });
    }

    /// The turn looks whether it may end while the user is still speaking.
    #[test]
    fn a_sentence_at_the_very_end_is_read_once_or_refused() {
        for _ in 0..1_000 {
            let inbox = open();
            let (taken_in, read) = thread::scope(|scope| {
                let speaks = scope.spawn(|| (0..3).filter(|i| inbox.say(&i.to_string()) == Said::Taken).count());
                let mut read = 0;
                while inbox.close() == End::Spoken {
                    read += inbox.take().len();
                }
                (speaks.join().unwrap(), read)
            });
            assert_eq!(taken_in, read);
        }
    }
}
