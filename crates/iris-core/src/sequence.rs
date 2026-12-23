//! Timer sequences: several steps, one after the other, as one timer ("ten minutes pasta, then five minutes rest", or
//! eight rounds of twenty seconds on and ten off).
//!
//! A sequence is an [`Entry`] of the kind `Timer` with a [`Sequence`]. Its `due_at`, `duration_ms` and `remaining_ms` are
//! those of the step that runs, so a pause, an alert and planning again work as for a plain timer. A step with `wait`
//! holds the sequence when it is over, until the user goes on; then `due_at` is empty, and nothing is left to ring.
//!
//! The app moves a sequence on when it rings, without loading the core. Both sides follow the same rules because both
//! are tested against the same cases: `specs/timer_sequence.json`.

use crate::entry::Entry;
use serde::{Deserialize, Deserializer, Serialize};

/// The limits of a sequence. The length of one step also holds for all of them together.
pub const MIN_STEPS: usize = 2;
pub const MAX_STEPS: usize = 20;
pub const MAX_ROUNDS: u32 = 20;
/// Steps over all rounds.
pub const MAX_PLAYED: u32 = 100;
pub const MIN_STEP_MS: i64 = 10_000;
pub const MAX_LENGTH_MS: i64 = 24 * 3_600_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// Empty when the user gave it none.
    #[serde(default)]
    pub name: String,
    pub duration_ms: i64,
    /// When this step is over, the sequence waits for the user. The very last step has nothing to wait for.
    #[serde(default)]
    pub wait: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sequence {
    pub steps: Vec<Step>,
    pub rounds: u32,
    /// The step that runs, counted from 0 over all rounds.
    pub at: u32,
}

/// Why steps make no sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    TooFewSteps,
    /// Too many steps, too many rounds, or too many steps over all rounds.
    TooManySteps,
    /// A step is too short or too long.
    StepLength,
    /// All steps of all rounds together are too long.
    TooLong,
}

/// What a sequence came to when its time ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// The step still runs, or the sequence is paused or waits already.
    Not,
    /// Another step runs.
    Step,
    /// The step is over, and the sequence waits for the user.
    Waits,
    /// The last step is over. The entry is left at that step, `due_at` is when it ended.
    Ended,
}

impl Sequence {
    /// A sequence at its first step.
    pub fn new(steps: Vec<Step>, rounds: u32) -> Result<Self, Limit> {
        let sequence = Self { steps, rounds, at: 0 };
        sequence.check().map(|()| sequence)
    }

    fn check(&self) -> Result<(), Limit> {
        if self.steps.len() < MIN_STEPS {
            return Err(Limit::TooFewSteps);
        }
        if self.steps.len() > MAX_STEPS || !(1..=MAX_ROUNDS).contains(&self.rounds) || self.played() > MAX_PLAYED {
            return Err(Limit::TooManySteps);
        }
        if self.steps.iter().any(|s| !(MIN_STEP_MS..=MAX_LENGTH_MS).contains(&s.duration_ms)) {
            return Err(Limit::StepLength);
        }
        if self.length_ms() > MAX_LENGTH_MS {
            return Err(Limit::TooLong);
        }
        Ok(())
    }

    /// Steps over all rounds.
    pub fn played(&self) -> u32 {
        self.steps.len() as u32 * self.rounds
    }

    /// All steps of all rounds, without the time it waits.
    pub fn length_ms(&self) -> i64 {
        self.steps.iter().map(|s| s.duration_ms).sum::<i64>() * i64::from(self.rounds)
    }

    /// The step at position `at` over all rounds.
    fn step_at(&self, at: u32) -> &Step {
        &self.steps[at as usize % self.steps.len()]
    }

    pub fn step(&self) -> &Step {
        self.step_at(self.at)
    }

    /// The step that runs within its round, from 1.
    pub fn step_number(&self) -> usize {
        self.at as usize % self.steps.len() + 1
    }

    /// The round that runs, from 1.
    pub fn round(&self) -> u32 {
        self.at / self.steps.len() as u32 + 1
    }

    fn is_last(&self) -> bool {
        self.at + 1 >= self.played()
    }

    /// Whether the user is still needed before the end.
    pub fn will_wait(&self) -> bool {
        (self.at..self.played().saturating_sub(1)).any(|at| self.step_at(at).wait)
    }

    /// The length of all steps after the one that runs.
    pub fn ahead_ms(&self) -> i64 {
        (self.at + 1..self.played()).map(|at| self.step_at(at).duration_ms).sum()
    }
}

/// What is stored, as long as it is a sequence. Anything else reads as `None`: the entry is then a plain timer of the
/// step that ran, and a list with it can still be read.
pub(crate) fn readable<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Sequence>, D::Error> {
    Ok(Sequence::from_value(serde_json::Value::deserialize(from)?))
}

impl Sequence {
    fn from_value(value: serde_json::Value) -> Option<Self> {
        serde_json::from_value::<Self>(value).ok().filter(|s| s.check().is_ok() && s.at < s.played())
    }

    /// The stored form of a sequence, `None` when it is none.
    pub fn from_json(text: &str) -> Option<Self> {
        Self::from_value(serde_json::from_str(text).ok()?)
    }
}

/// The rules of a sequence. On an entry without one they do nothing.
impl Entry {
    /// The sequence holds after a step until the user goes on.
    pub fn waits(&self) -> bool {
        self.sequence.is_some() && self.due_at.is_none() && self.remaining_ms == 0
    }

    /// Where the sequence stands at `now_ms`. A step begins when the one before was to end, however late this is asked,
    /// so nothing drifts. A step that waits is never passed.
    pub fn catch_up(&mut self, now_ms: i64) -> Moved {
        let mut moved = Moved::Not;
        let Some(sequence) = self.sequence.as_mut().filter(|_| self.remaining_ms == 0) else { return moved };
        while let Some(due) = self.due_at.filter(|due| *due <= now_ms) {
            if sequence.is_last() {
                return Moved::Ended;
            }
            if sequence.step().wait {
                self.due_at = None;
                return Moved::Waits;
            }
            sequence.at += 1;
            self.duration_ms = sequence.step().duration_ms;
            self.due_at = Some(due + self.duration_ms);
            moved = Moved::Step;
        }
        moved
    }

    /// Starts the step at position `at` now.
    pub fn play(&mut self, at: u32, now_ms: i64) {
        let Some(sequence) = self.sequence.as_mut() else { return };
        sequence.at = at;
        self.duration_ms = sequence.step().duration_ms;
        self.remaining_ms = 0;
        self.due_at = Some(now_ms + self.duration_ms);
    }

    /// Goes on to the next step now, whether the sequence runs, is paused or waits. False when this was the last one:
    /// nothing changes then, and the sequence is over.
    pub fn skip(&mut self, now_ms: i64) -> bool {
        let next = self.sequence.as_ref().filter(|s| !s.is_last()).map(|s| s.at + 1);
        next.inspect(|at| self.play(*at, now_ms)).is_some()
    }
}

#[cfg(test)]
mod tests;
