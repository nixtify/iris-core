//! The labels of the local network (the brain's acts, such as `timer_set` or `school_room`), as the modules declare
//! them: which feature a label belongs to, how it is offered and named to the user, and how the network's context
//! line writes it. No word of a language is in this file; the words are in `modules/<id>/lang/<code>.toml`.

use crate::lang::Pattern;
use crate::modules::{all, Module};

fn owner(label: &str) -> Option<&'static Module> {
    all().iter().find(|m| m.labels.contains_key(label))
}

fn words(label: &str, lang: &str) -> Option<&'static crate::modules::LabelWords> {
    let m = owner(label)?;
    m.words.get(lang).and_then(|w| w.labels.get(label)).or_else(|| m.words.get("en").and_then(|w| w.labels.get(label)))
}

/// The module a label belongs to.
pub fn module(label: &str) -> Option<&'static str> {
    owner(label).map(|m| m.id.as_str())
}

/// A short heading to tap ("Raum", "Timer stellen …"); `None`: the label is not offered as a choice.
pub fn title(label: &str, lang: &str) -> Option<&'static str> {
    words(label, lang)?.title.as_deref()
}

/// The label inside a sentence ("deinen Stundenplan"); `None` when the module gives no name.
pub fn name(label: &str, lang: &str) -> Option<&'static str> {
    words(label, lang)?.name.as_deref()
}

/// How the network's context line writes the label ("next lesson"); `None`: the label as it is, with spaces.
pub fn context(label: &str) -> Option<&'static str> {
    owner(label)?.labels.get(label)?.context.as_deref()
}

/// The group of labels that may be offered side by side ("clock" for alarms, timers and the time); `None` when the
/// label stands alone.
pub fn group(label: &str) -> Option<&'static str> {
    owner(label)?.group.as_deref()
}

/// Whether the label stands for something that is done, and not for something that is told.
pub fn acts(label: &str) -> bool {
    owner(label).and_then(|m| m.labels.get(label)).is_some_and(|l| l.acts)
}

/// How a sentence of this label asks for it not to be done, when the module says so itself.
pub fn refused(label: &str, lang: &str) -> Option<&'static Pattern> {
    words(label, lang)?.refused.as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modules_say_how_a_label_is_offered_named_and_written_for_the_network() {
        assert_eq!(title("school_room", "de"), Some("Raum"));
        assert_eq!(title("timer_set", "en"), Some("Set a timer …"));
        assert_eq!(title("timer_set", "fr"), Some("Set a timer …"));
        assert_eq!(name("school_timetable", "de"), Some("deinen Stundenplan"));
        assert_eq!(title("smalltalk_thanks", "de"), None);
        assert_eq!(name("smalltalk_thanks", "en"), Some("a thank you"));
        assert_eq!(context("school_next_lesson"), Some("next lesson"));
        assert_eq!(context("timer_query"), None);
        assert_eq!((group("alarm_set"), group("time"), group("lyrics"), group("flashlight_on")), (Some("clock"), Some("clock"), Some("music"), None));
        assert_eq!(title("no_such_label", "de"), None);
    }

    #[test]
    fn every_label_belongs_to_one_module() {
        let mut seen = std::collections::HashSet::new();
        for m in all() {
            for l in m.labels.keys() {
                assert!(seen.insert(l.clone()), "label {l} is in two modules");
            }
        }
    }
}
