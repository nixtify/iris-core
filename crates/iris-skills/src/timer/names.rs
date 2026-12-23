//! The names of timers: the one a new timer gets from a sentence, and which timer a sentence or a call means.

use super::sequence;
use iris_core::{Cx, Entry};

/// What is left of the sentence once the duration and the skill's own words are gone: the timer's name.
pub(super) fn name_in(cx: &Cx, used: &[bool]) -> String {
    let (noise, suffixes) = (cx.list("noise"), cx.list("name_suffix"));
    let mut parts = Vec::new();
    for (i, token) in cx.utt.tokens.iter().enumerate() {
        if used[i] || cx.lang.number(&token.norm).is_some() || token.norm.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        // "Nudeltimer" names the timer in one word
        if let Some(stem) = suffixes.iter().find_map(|s| token.norm.strip_suffix(s.as_str()).filter(|stem| stem.chars().count() >= 2)) {
            let stem = stem.trim_end_matches('-');
            parts.push(token.orig.chars().take(stem.chars().count()).collect::<String>());
            continue;
        }
        if !noise.contains(&token.norm) {
            parts.push(token.orig.clone());
        }
    }
    iris_core::text::capitalise(&parts.join(" "))
}

/// Whether the sentence names this timer: its name, or a word like "Nudeltimer" whose first part begins its name.
fn names(cx: &Cx, entry: &Entry, said: &str) -> bool {
    let Some(name) = label(cx, entry).map(|n| n.to_lowercase()) else { return false };
    said.contains(&name)
        || said.split(' ').any(|w| cx.list("name_suffix").iter().any(|s| w.strip_suffix(s.as_str()).is_some_and(|stem| stem.chars().count() >= 3 && name.starts_with(stem.trim_end_matches('-')))))
}

/// The timers among `timers` that the sentence names. The name of a timer or of a whole sequence goes before that of a
/// step, and a step says which sequence is meant only when no other one has it.
pub(super) fn named(cx: &Cx, timers: &[Entry]) -> Vec<Entry> {
    let said = &cx.utt.norm;
    let own: Vec<Entry> = timers.iter().filter(|t| names(cx, t, said)).cloned().collect();
    if !own.is_empty() {
        return own;
    }
    let by_step: Vec<Entry> = timers.iter().filter(|t| sequence::names_step(cx, t, said)).cloned().collect();
    if by_step.len() == 1 { by_step } else { Vec::new() }
}

/// Whether a sentence that names none of `timers` means the only one there is. For a sequence not when it names something
/// else ("Lösche den Timer Eier" while "Kochen" runs): the user is asked then, and may answer yes.
pub(super) fn only_one(cx: &Cx, timers: &[Entry], answering: bool) -> bool {
    let [one] = timers else { return false };
    let yes = answering && cx.lang.dialog.is_yes(&cx.utt.norm);
    one.sequence.is_none() || yes || !sequence::names_something(cx)
}

/// The name the user gave it, if any.
pub(super) fn label(cx: &Cx, entry: &Entry) -> Option<String> {
    let unnamed = if entry.sequence.is_some() { "sequence_name" } else { "default_name" };
    (entry.title != cx.msg(unnamed, &[])).then(|| entry.title.clone())
}

pub(super) fn same_name(title: &str, label: &str) -> bool {
    title.trim().to_lowercase() == label.trim().to_lowercase()
}

/// The timers of that name, or else the sequences that have a step of that name.
pub(super) fn labelled(timers: &[Entry], label: &str) -> Vec<Entry> {
    let own: Vec<Entry> = timers.iter().filter(|t| same_name(&t.title, label)).cloned().collect();
    if own.is_empty() { timers.iter().filter(|t| sequence::has_step(t, label)).cloned().collect() } else { own }
}
