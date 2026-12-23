//! Which text of a streamed reply may be shown while it is written.
//!
//! Thinking comes in a field of its own or between `<think>` and `</think>` and is left out
//! ([`iris_cloud::plain::strip_thinking`]). A server of the user's own may leave out the opening tag, because its chat
//! template already wrote it: such a reply looks like an answer until `</think>` comes, and by then it was shown, or read
//! aloud. So the text of a model on such a server is held back until it is clear what it is. Once a finished answer showed
//! that the model does not begin inside a thought, its next ones are shown at once. Replies to the user's words and replies
//! to the results of tools are told apart, because many templates open a thought only before the first kind.

use crate::Provider;
use iris_cloud::plain::strip_thinking;
use std::collections::BTreeMap;
use std::sync::Mutex;

const OPEN: &str = "<think>";
const CLOSE: &str = "</think>";

/// Server, model, and whether the reply follows the results of tools.
type Key = (String, String, bool);

/// Whether such replies begin with the answer (`true`) or inside a thought. For as long as the process runs, because the
/// host makes a new agent for each turn.
static BEGINS_WITH_ANSWER: Mutex<BTreeMap<Key, bool>> = Mutex::new(BTreeMap::new());

fn key(provider: &Provider, model: &str, after_tools: bool) -> Option<Key> {
    match provider {
        Provider::Custom { base_url } => Some((base_url.trim().to_string(), model.to_string(), after_tools)),
        // both keep thinking apart or mark both of its ends
        Provider::OpenRouter | Provider::Venice => None,
    }
}

/// Whether a reply of this model may begin inside a thought that nothing marks.
pub(crate) fn may_begin_in_a_thought(provider: &Provider, model: &str, after_tools: bool) -> bool {
    key(provider, model, after_tools).is_some_and(|k| BEGINS_WITH_ANSWER.lock().unwrap().get(&k) != Some(&true))
}

/// Whether a reply of this model began inside a thought that nothing marked before.
pub(crate) fn began_in_a_thought(provider: &Provider, model: &str, after_tools: bool) -> bool {
    key(provider, model, after_tools).is_some_and(|k| BEGINS_WITH_ANSWER.lock().unwrap().get(&k) == Some(&false))
}

/// Keeps what a reply showed. The end of a thought always tells; that there was none tells only when the reply is `finished`
/// and an answer: one that broke off or calls a tool may be a thought to its last word. A model that began inside a
/// thought once is not trusted with that kind of reply again.
pub(crate) fn learn(provider: &Provider, model: &str, after_tools: bool, text: &str, finished: bool) {
    let Some(k) = key(provider, model, after_tools) else { return };
    let mut known = BEGINS_WITH_ANSWER.lock().unwrap();
    if text.contains(CLOSE) && !marks_its_beginning(text) {
        known.insert(k, false);
    } else if finished && !text.trim().is_empty() {
        known.entry(k).or_insert(true);
    }
}

/// Whether nothing in the text says where a thought ends or that one began.
pub(crate) fn is_unmarked(text: &str) -> bool {
    !text.contains(CLOSE) && !marks_its_beginning(text)
}

/// Only at the beginning: a thought may itself speak of the tag.
fn marks_its_beginning(text: &str) -> bool {
    text.trim_start().starts_with(OPEN)
}

/// The part of the text so far that is certainly answer. `held`: the reply may begin inside a thought.
pub(crate) fn certain(text: &str, held: bool) -> String {
    if held && is_unmarked(text) {
        return String::new();
    }
    // the last characters may be the beginning of a tag
    let cut = [OPEN, CLOSE].iter().flat_map(|tag| (1..tag.len()).filter(|n| text.ends_with(&tag[..*n]))).max().unwrap_or(0);
    strip_thinking(&text[..text.len() - cut])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(name: &str) -> Provider {
        Provider::Custom { base_url: format!("https://{name}.example.org/v1") }
    }

    #[test]
    fn a_model_of_an_own_server_is_trusted_after_a_finished_answer_without_a_stray_end() {
        let p = own("plain");
        assert!(may_begin_in_a_thought(&p, "m", false));
        learn(&p, "m", false, " ", true);
        learn(&p, "m", false, "Der Nutzer will", false);
        assert!(may_begin_in_a_thought(&p, "m", false), "neither an empty reply nor one without its end tells");
        learn(&p, "m", false, "Hallo.", true);
        assert!(!may_begin_in_a_thought(&p, "m", false));
        assert!(may_begin_in_a_thought(&p, "other", false) && may_begin_in_a_thought(&own("elsewhere"), "m", false));
        // both ends marked: nothing to hold back
        learn(&p, "marked", false, "<think>hm</think>Hallo.", true);
        assert!(!may_begin_in_a_thought(&p, "marked", false));
        assert!(!may_begin_in_a_thought(&Provider::Venice, "m", false) && !may_begin_in_a_thought(&Provider::OpenRouter, "m", true));
    }

    #[test]
    fn answers_to_the_user_and_answers_to_tools_are_learnt_apart() {
        let p = own("kinds");
        learn(&p, "m", true, "Morgen wird es sonnig.", true);
        assert!(!may_begin_in_a_thought(&p, "m", true) && may_begin_in_a_thought(&p, "m", false));
        learn(&p, "m", false, "Der Nutzer grüßt.</think>Hallo.", false);
        assert!(began_in_a_thought(&p, "m", false) && !may_begin_in_a_thought(&p, "m", true));
    }

    #[test]
    fn a_model_that_began_inside_a_thought_is_never_trusted_again() {
        let p = own("template");
        learn(&p, "m", false, "Hallo.", true);
        learn(&p, "m", false, "Der Nutzer grüßt.</think>Hallo.", false);
        learn(&p, "m", false, "Hallo.", true);
        assert!(may_begin_in_a_thought(&p, "m", false));
        // a thought that speaks of the tag has no marked beginning
        learn(&p, "speaks", false, "Der Nutzer fragt nach <think>. Es beginnt einen Gedanken.</think>Gern.", true);
        assert!(began_in_a_thought(&p, "speaks", false));
    }

    #[test]
    fn a_tag_that_is_not_whole_yet_is_not_shown() {
        assert_eq!(certain("Gern.<thi", false), "Gern.");
        assert_eq!(certain("<", false), "");
        assert_eq!(certain("<think>Er will</thi", true), "");
        assert_eq!(certain("a < b", false), "a < b");
        assert_eq!(certain("Der Nutzer will</think", true), "");
        assert_eq!(certain("Der Nutzer will</think>Gern", true), "Gern");
        assert_eq!(certain("Größe: 5 <", false), "Größe: 5");
    }
}
