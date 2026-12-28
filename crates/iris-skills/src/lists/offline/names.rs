//! Which entries a sentence names, word for word.

use super::All;
use iris_core::Entry;

/// The open entries (on `list` when given) that `words` name. The longest name that fits takes its words: "die rote
/// Paprika" is "Rote Paprika" and not "Paprika" too, on whichever list they are.
pub(super) fn named_in(all: &All, list: Option<&String>, words: &[&str]) -> Vec<Entry> {
    let entries: Vec<&Entry> = all.open().collect();
    let mut names: Vec<Vec<String>> = entries.iter().map(|e| name(e)).filter(|n| !n.is_empty()).collect();
    names.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    names.dedup();
    let mut taken = vec![false; words.len()];
    names.retain(|n| {
        let mut said = false;
        for at in 0..(words.len() + 1).saturating_sub(n.len()) {
            let here = at..at + n.len();
            if !taken[here.clone()].contains(&true) && words[here.clone()].iter().zip(n).all(|(a, b)| a == b) {
                taken[here].fill(true);
                said = true;
            }
        }
        said
    });
    entries.into_iter().filter(|e| list.is_none_or(|l| *l == e.collection) && names.contains(&name(e))).cloned().collect()
}

fn name(entry: &Entry) -> Vec<String> {
    entry.title.to_lowercase().split_whitespace().map(str::to_string).collect()
}
