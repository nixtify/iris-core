//! What changed between two states of a text, for the preview of a draft: line by line, and within a line word by word.

use similar::{ChangeTag, DiffTag, TextDiff};
use std::time::{Duration, Instant};

/// This many unchanged lines are shown around a change.
const CONTEXT: usize = 3;

/// Two texts with nothing in common need time that grows with the square of their lines. After this long the person gets
/// both as they are.
pub(crate) const PATIENCE: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Comparison {
    /// The places that differ, in their order, each with some lines around it.
    Places(Vec<Place>),
    /// Comparing them took too long.
    Whole { old: String, new: String },
}

/// Lines that follow each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The number of its first line in the old and in the new text, counted from 1.
    pub old_first: usize,
    pub new_first: usize,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub side: Side,
    /// The line without its end, in pieces. `true` marks the words that make it differ from the line it replaces or is
    /// replaced by. A line that is new or gone as a whole has none.
    pub pieces: Vec<(bool, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Both,
    /// The line is gone.
    Old,
    /// The line is new.
    New,
}

/// The text with every line ended alike, also the last one: how a line ends is no difference.
fn even(text: &str) -> String {
    text.lines().flat_map(|line| [line, "\n"]).collect()
}

fn diff<'a>(old: &'a str, new: &'a str, until: Instant) -> TextDiff<'a, 'a, str> {
    TextDiff::configure().deadline(until).diff_lines(old, new)
}

/// How many lines differ; one that was replaced counts once. After `until` the number may be too high.
pub(crate) fn changed_lines(old: &str, new: &str, until: Instant) -> usize {
    let count = |op: &similar::DiffOp| match op.tag() {
        DiffTag::Equal => 0,
        _ => op.old_range().len().max(op.new_range().len()),
    };
    diff(&even(old), &even(new), until).ops().iter().map(count).sum()
}

pub(crate) fn compare(old: &str, new: &str, patience: Duration) -> Comparison {
    let until = Instant::now() + patience;
    let (old_lines, new_lines) = (even(old), even(new));
    let diff = diff(&old_lines, &new_lines, until);
    let mut places = Vec::new();
    for group in diff.grouped_ops(CONTEXT) {
        let mut lines = Vec::new();
        for op in &group {
            for change in diff.iter_inline_changes_deadline(op, Some(until)) {
                let side = match change.tag() {
                    ChangeTag::Equal => Side::Both,
                    ChangeTag::Delete => Side::Old,
                    ChangeTag::Insert => Side::New,
                };
                let pieces = change.values().iter().map(|(marked, text)| (*marked, text.trim_end_matches('\n').to_string()));
                lines.push(Line { side, pieces: pieces.filter(|(_, text)| !text.is_empty()).collect() });
            }
        }
        let first = |range: Option<std::ops::Range<usize>>| range.map_or(1, |range| range.start + 1);
        places.push(Place { old_first: first(group.first().map(|op| op.old_range())), new_first: first(group.first().map(|op| op.new_range())), lines });
    }
    if Instant::now() > until {
        return Comparison::Whole { old: old.into(), new: new.into() };
    }
    Comparison::Places(places)
}

#[cfg(test)]
mod tests;
