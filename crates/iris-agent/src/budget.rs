//! How much of a request each part may take up, in estimated tokens ([`crate::tokens::estimate`]) unless it says
//! otherwise. What the user says is never cut. The character has its budget in its own pack (`max_tokens`,
//! personas/README.md), and how many earlier messages go along is [`crate::MAX_HISTORY`].

/// All guidance in the system instruction together, with the modules' ids. The least likely modules are left out.
pub const GUIDANCE: usize = 800;
/// The earlier messages of the conversation, as they stand in the request: with a backslash before every quotation mark.
/// More than [`crate::MAX_HISTORY`] of them never go along, however short they are.
pub const HISTORY: usize = 4_000;
/// What is known about the user, in bytes.
pub const MEMORY_BYTES: usize = 8 * 1024;
/// The result of one tool call. A larger one is cut, and the model can load the rest ([`crate::cut`]).
pub const RESULT: usize = 2_000;
/// All results of one turn together: a later one gets what is left.
pub const RESULTS: usize = 8_000;
/// What a result gets even when nothing is left: whether it worked, why not, and how much there is. At most 48 calls of
/// a turn are carried out, so with this too the results alone never fill a request
/// ([`crate::provider::MAX_REQUEST_BYTES`]), not even when each of their characters needs a backslash there.
pub const SMALLEST_RESULT: usize = 200;

/// The most bytes whose estimate is `tokens`.
pub(crate) const fn bytes(tokens: usize) -> usize {
    tokens * 3
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{MAX_REQUEST_BYTES, MAX_TOOL_CALLS};
    use crate::{agent::MAX_ROUNDS, select, tokens};
    use iris_core::actions::registry;
    use iris_core::tool;
    use std::collections::BTreeMap;

    #[test]
    fn the_results_of_a_turn_alone_never_fill_a_request() {
        let most = RESULTS + MAX_ROUNDS * MAX_TOOL_CALLS * SMALLEST_RESULT;
        // a result is a text in the request, where a quotation mark takes two bytes
        assert!(2 * bytes(most) < MAX_REQUEST_BYTES, "{most}");
        assert_eq!((tokens::estimate(&"a".repeat(bytes(7))), tokens::estimate(&"a".repeat(bytes(7) + 1))), (7, 8));
    }

    /// The most a first request spends on tools: the base modules, the four largest others (three likely ones and that of
    /// the request before) and `load_module`. Raise the number only on purpose, and say so in the PR.
    #[test]
    fn the_tools_of_a_request_stay_below_what_they_take_today() {
        const TOOLS: usize = 10_400;
        let all: Vec<_> = registry().all().iter().collect();
        for lang in ["de", "en"] {
            let size = |likely: &[String]| {
                let tools = tool::tools(&select::offered(&all, likely), lang);
                let load = select::load_tool(&select::loadable(&all, &tools), lang);
                tools.iter().chain(&load).map(|t| tokens::estimate(&t.function().to_string())).sum::<usize>()
            };
            let mut others: BTreeMap<&str, usize> = BTreeMap::new();
            for action in &all {
                others.entry(action.family()).or_insert_with(|| size(&[action.family().to_string()]));
            }
            let mut others: Vec<(&str, usize)> = others.into_iter().collect();
            others.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
            let likely: Vec<String> = others.iter().take(select::TOP_K + 1).map(|(m, _)| m.to_string()).collect();
            assert!(size(&likely) <= TOOLS, "{} tokens in {lang}, with {likely:?}", size(&likely));
        }
    }
}
