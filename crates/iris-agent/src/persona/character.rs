//! A persona pack with the position of each of its dials: what one turn speaks as.

use super::{Address, Persona, Step};
use std::sync::Arc;

/// A pack, the chosen step of every dial and how the user is addressed. Without a choice each stands on the pack's default.
/// It keeps its pack: a turn ends as the character it began with, also when the user deletes that one meanwhile.
#[derive(Debug, Clone, PartialEq)]
pub struct Character {
    persona: Arc<Persona>,
    /// One position per dial, in the order of the pack.
    positions: Vec<usize>,
    address: Address,
}

/// A choice the pack does not have.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NoSuchChoice {
    #[error("{pack} has no dial `{dial}`")]
    Dial { pack: String, dial: String },
    #[error("{pack}: the dial `{dial}` has no step {step}, the last one is {last}")]
    Step { pack: String, dial: String, step: usize, last: usize },
}

impl Character {
    /// `persona` with every dial on its default and its own form of address.
    pub fn new(persona: &Arc<Persona>) -> Self {
        Self { persona: persona.clone(), positions: persona.dials().iter().map(|d| d.default_step()).collect(), address: persona.address() }
    }

    /// The same character with the dial `id` on `step`, counted from 0.
    pub fn with(mut self, id: &str, step: usize) -> Result<Self, NoSuchChoice> {
        let pack = || self.persona.id().to_string();
        let Some((n, dial)) = self.persona.dials().iter().enumerate().find(|(_, d)| d.id() == id) else {
            return Err(NoSuchChoice::Dial { pack: pack(), dial: id.to_string() });
        };
        let last = dial.steps().len() - 1;
        if step > last {
            return Err(NoSuchChoice::Step { pack: pack(), dial: id.to_string(), step, last });
        }
        self.positions[n] = step;
        Ok(self)
    }

    /// The same character with another form of address.
    pub fn addressing(self, address: Address) -> Self {
        Self { address, ..self }
    }

    pub fn address(&self) -> Address {
        self.address
    }

    pub fn persona(&self) -> &Persona {
        &self.persona
    }

    /// The chosen steps, in the order of the pack.
    pub fn steps(&self) -> impl Iterator<Item = &Step> {
        self.persona.dials().iter().zip(&self.positions).map(|(d, &n)| &d.steps()[n])
    }

    /// What the model reads about this character: the pack's text and the texts of the chosen steps.
    pub fn text(&self, lang: &str) -> String {
        lines(self.persona.text(lang), self.steps().map(|s| s.text(lang)))
    }

    /// Whether a chosen step lets her turn down a mere amusement.
    pub fn may_decline(&self) -> bool {
        self.steps().any(Step::may_decline)
    }
}

/// The pack's text and the texts of steps, one below the other; an empty one leaves no line.
pub(super) fn lines<'a>(text: &str, steps: impl Iterator<Item = &'a str>) -> String {
    let mut out = text.to_string();
    for step in steps.filter(|s| !s.is_empty()) {
        out.push('\n');
        out.push_str(step);
    }
    out
}
