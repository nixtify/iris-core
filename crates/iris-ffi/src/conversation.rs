//! A conversation without hands, across the boundary: what a sentence is that the user said while Iris spoke. That a
//! turn is spoken goes with `agent_turn` (`spoken`), how far an answer was heard with [`crate::History::apply`].

use crate::IrisCore;
use iris_agent::conversation;

/// What a sentence is that the user said while Iris spoke, or right after it (`IrisCore::agent_heard`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Heard {
    /// A listener's "mhm" or "okay", or no word at all: nothing to send, and Iris may go on reading.
    Reaction,
    /// Nothing but words that stop: Iris falls silent. Whether something else stops with it is the app's to say.
    Stop,
    /// It goes to the model, with `agent_interject` while a turn runs and else with `agent_turn`.
    Sentence,
}

impl From<conversation::Heard> for Heard {
    fn from(heard: conversation::Heard) -> Self {
        match heard {
            conversation::Heard::Reaction => Self::Reaction,
            conversation::Heard::Stop => Self::Stop,
            conversation::Heard::Sentence => Self::Sentence,
        }
    }
}

#[uniffi::export]
impl IrisCore {
    /// What `text` is, said in the language `lang` during a conversation. `said`: what Iris has said aloud of the answer
    /// she is reading, or the whole of her last one; "" when there is none.
    ///
    /// Never [`Heard::Reaction`] for a word while a question or a confirmation is open: a confirmation of `agent_open` that
    /// is `asked`, a question of the core's skills, or one in `said`. "Ja" then answers it. A confirmation that is not
    /// Iris's last question any more cannot be agreed to with a bare word, and a draft among them waits for days. Never waits, and may be called from any thread.
    pub fn agent_heard(&self, text: String, lang: String, said: String) -> Heard {
        // the engine is taken while a turn runs, and no question of a skill is open then
        let asked = self.engine.try_lock().is_ok_and(|engine| engine.has_question());
        let asked = asked || self.agent.open(self.phone.as_ref()).iter().any(|question| question.asked) || conversation::asks(&said);
        conversation::heard(&text, &lang, asked).into()
    }
}
