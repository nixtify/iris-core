//! What Iris works on, in a word ("Homework"): the host shows it while an action runs. The words are `[steps]` of
//! `modules/<id>/lang/<code>.toml`.

use super::get;
use crate::actions::Action;

/// Longest word, in characters: it stands beside a small ring, on a narrow phone with large type too.
const MAX_CHARS: usize = 20;

/// The word for the action `id` in `lang` (English when the module has none in it): the action's own, or its module's.
pub fn step_word(id: &str, lang: &str) -> Option<&'static str> {
    let module = get(id.split('.').next()?)?;
    let in_language = |code: &str| module.words.get(code).and_then(|w| w.steps.get(id).or_else(|| w.steps.get(&module.id)));
    in_language(lang).or_else(|| in_language("en")).map(String::as_str)
}

/// What is wrong with an entry of `[steps]`: it names a thing and is no sentence.
pub(super) fn problem(module: &str, actions: &[Action], key: &str, word: &str) -> Option<String> {
    if key != module && !actions.iter().any(|a| a.id == key) {
        return Some(format!("{key} is neither the module nor one of its actions"));
    }
    let words = word.split(' ').count();
    let fits = word.chars().count() <= MAX_CHARS && words <= 2 && word.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '-') && !word.trim().is_empty();
    (!fits).then(|| format!("{key}: {word:?} is not one or two plain words of at most {MAX_CHARS} characters"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::{all, parse};

    #[test]
    fn an_action_has_its_own_word_or_its_modules() {
        assert_eq!(step_word("school.homework", "de"), Some("Hausaufgaben"));
        assert_eq!(step_word("school.cancelled", "de"), Some("Stundenplan"));
        assert_eq!(step_word("school.homework", "en"), Some("Homework"));
        assert_eq!(step_word("weather.hourly", "fr"), Some("Weather"));
        assert_eq!(step_word("teapot.boil", "de"), None);
    }

    #[test]
    fn every_module_with_actions_names_its_work_in_every_language() {
        for m in all().iter().filter(|m| !m.actions.is_empty()) {
            for (code, words) in &m.words {
                assert!(words.steps.contains_key(&m.id), "modules/{}/lang/{code}.toml has no word for the module in [steps]", m.id);
            }
        }
    }

    #[test]
    fn a_word_that_is_a_sentence_or_belongs_to_nothing_is_refused() {
        let module = "[module]\nid = \"kettle\"\nprofiles = [\"mobile\"]\n[[action]]\nid = \"kettle.boil\"\nrisk = \"act\"\nexec = \"host\"\nargs = []\n";
        let steps = |entry: &str| parse("kettle", module, &[("en", &format!("[steps]\n{entry}\n"))], None).map(|_| ());
        assert_eq!(steps("kettle = \"Hot water\""), Ok(()));
        for wrong in ["kettle = \"Boiling the water\"", "kettle = \"Boiling …\"", "kettle = \"\"", "teapot = \"Tea\"", "\"kettle.pour\" = \"Tea\""] {
            assert!(steps(wrong).unwrap_err().contains("[steps]"), "{wrong}");
        }
    }
}
