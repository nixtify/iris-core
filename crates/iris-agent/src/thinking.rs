//! Which text of a streamed reply may be shown while it is written.
//!
//! Thinking comes in a field of its own or between `<think>` and `</think>` and is left out
//! ([`iris_cloud::plain::strip_thinking`]). A server of the user's own may leave out the opening tag, because its chat
//! template already wrote it: such a reply looks like an answer until `</think>` comes, and by then it was shown, or read
//! aloud. So the text of a model on such a server is held back until it is clear what it is. Once a whole reply showed that
//! the model does not begin inside a thought, its next ones are shown at once.

use crate::Provider;
use iris_cloud::plain::strip_thinking;
use std::collections::BTreeMap;
use std::sync::Mutex;

const OPEN: &str = "<think>";
const CLOSE: &str = "</think>";

/// By server and model: whether its replies begin with the answer (`true`) or inside a thought. For as long as the process
/// runs, because the host makes a new agent for each turn.
static BEGINS_WITH_ANSWER: Mutex<BTreeMap<(String, String), bool>> = Mutex::new(BTreeMap::new());

fn key(provider: &Provider, model: &str) -> Option<(String, String)> {
    match provider {
        Provider::Custom { base_url } => Some((base_url.trim().to_string(), model.to_string())),
        // both keep thinking apart or mark both of its ends
        Provider::OpenRouter | Provider::Venice => None,
    }
}

/// Whether a reply of this model may begin inside a thought that nothing marks.
pub(crate) fn may_begin_in_a_thought(provider: &Provider, model: &str) -> bool {
    key(provider, model).is_some_and(|k| BEGINS_WITH_ANSWER.lock().unwrap().get(&k) != Some(&true))
}

/// Keeps what a whole reply showed. `first`: it answers the user's words, not the results of tools, before which some
/// templates open no thought. A model that began inside a thought once is never trusted again.
pub(crate) fn learn(provider: &Provider, model: &str, text: &str, first: bool) {
    let Some(k) = key(provider, model) else { return };
    let mut known = BEGINS_WITH_ANSWER.lock().unwrap();
    if begins_in_a_thought(text) {
        known.insert(k, false);
    } else if first && !text.trim().is_empty() {
        known.entry(k).or_insert(true);
    }
}

fn begins_in_a_thought(text: &str) -> bool {
    text.find(CLOSE).is_some_and(|close| text.find(OPEN).is_none_or(|open| close < open))
}

/// The part of the text so far that is certainly answer. `held`: the reply may begin inside a thought.
pub(crate) fn certain(text: &str, held: bool) -> String {
    if held && !text.contains(CLOSE) && !text.trim_start().starts_with(OPEN) {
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
    fn a_model_of_an_own_server_is_trusted_after_a_whole_reply_without_a_stray_end() {
        let p = own("plain");
        assert!(may_begin_in_a_thought(&p, "m"));
        learn(&p, "m", " ", true);
        learn(&p, "m", "Nach dem Werkzeug.", false);
        assert!(may_begin_in_a_thought(&p, "m"), "neither an empty reply nor one after tools tells");
        learn(&p, "m", "Hallo.", true);
        assert!(!may_begin_in_a_thought(&p, "m"));
        assert!(may_begin_in_a_thought(&p, "other") && may_begin_in_a_thought(&own("elsewhere"), "m"));
        // both ends marked: nothing to hold back
        learn(&p, "marked", "<think>hm</think>Hallo.", true);
        assert!(!may_begin_in_a_thought(&p, "marked"));
        assert!(!may_begin_in_a_thought(&Provider::Venice, "m") && !may_begin_in_a_thought(&Provider::OpenRouter, "m"));
    }

    #[test]
    fn a_model_that_began_inside_a_thought_is_never_trusted_again() {
        let p = own("template");
        learn(&p, "m", "Hallo.", true);
        learn(&p, "m", "Der Nutzer grüßt.</think>Hallo.", false);
        learn(&p, "m", "Hallo.", true);
        assert!(may_begin_in_a_thought(&p, "m"));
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
