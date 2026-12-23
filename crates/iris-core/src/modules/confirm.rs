//! How the user says yes to an action by naming it (`[confirm]` in a module's `lang/<code>.toml`): the words that stand
//! for the action, and the sentence Iris offers.

use crate::actions::Action;
use serde::Deserialize;

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmWords {
    /// Beginnings of words that stand for the action: "delet" for delete, deleting, deleted.
    pub words: Vec<String>,
    /// A sentence that agrees and names the action, such as "Yes, call {contact}". `{argument}` is replaced by the
    /// checked argument, and a yes must then name that too: who gets a message is a part of what is agreed to.
    #[serde(default)]
    pub yes: Option<String>,
}

impl ConfirmWords {
    /// The arguments the sentence names, in its order.
    pub fn slots(&self) -> Vec<&str> {
        let pieces = self.yes.iter().flat_map(|yes| yes.split('{').skip(1));
        pieces.filter_map(|piece| Some(piece.split_once('}')?.0)).collect()
    }

    /// What is wrong with the words of `action`, if anything.
    pub(super) fn problem(&self, action: &Action) -> Option<String> {
        if self.words.is_empty() || self.words.iter().any(|w| w.trim().is_empty() || w.contains(char::is_whitespace)) {
            return Some("words needs beginnings of single words".into());
        }
        let unknown = self.slots().into_iter().find(|slot| !action.args.iter().any(|a| a.name == *slot))?;
        Some(format!("{{{unknown}}} is no argument"))
    }
}

/// The words for action `id` in `lang`; the English ones for a language its module does not have. `None` when the
/// module has none for this action.
pub fn confirm_words(id: &str, lang: &str) -> Option<&'static ConfirmWords> {
    let words = &super::get(id.split('.').next()?)?.words;
    words.get(lang).or_else(|| words.get("en"))?.confirm.get(id)
}
