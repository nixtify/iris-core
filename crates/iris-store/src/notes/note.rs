//! Single notes: a title and a Markdown text.

use crate::refusal::{Refusal, Result};
use crate::rows::{columns, reorder_row};
use crate::text::{clean_name, unix};
use crate::workspace::{Edit, Reader, Slot, Table};
use iris_core::actions::DEFAULT_MARKDOWN_BYTES;

const TITLE_MAX: usize = 200;

/// A passage of more bytes is not replaced directly (`DRAFTS.md`).
const PASSAGE_DIRECT: usize = 1024;

/// Nor is one that makes up more than half of the text, unless the whole text has no more characters than this.
const SHORT_TEXT: usize = 200;

/// Adds a note behind the others in `folder` (`None` is the top level) and returns its id. Titles need not be unique.
pub fn create(e: &mut Edit, folder: Option<&str>, title: &str, body: &str) -> Result<String> {
    let title = clean(title)?;
    Ok(e.insert(Table::Note, columns([("folder_id", folder.into()), ("title", title.into()), ("body", body.into())]))?)
}

pub fn rename(e: &mut Edit, id: &str, title: &str) -> Result<()> {
    let title = clean(title)?;
    Ok(e.update(Table::Note, id, columns([("title", title.into())]))?)
}

/// Moves a note into `folder`, behind what is there.
pub fn move_to(e: &mut Edit, id: &str, folder: Option<&str>) -> Result<()> {
    Ok(e.update(Table::Note, id, columns([("folder_id", folder.into())]))?)
}

/// Pinned notes come first, however their folder is sorted.
pub fn set_pinned(e: &mut Edit, id: &str, pinned: bool) -> Result<()> {
    Ok(e.update(Table::Note, id, columns([("pinned", i64::from(pinned).into())]))?)
}

/// Puts a note at another place in the manual order of its folder.
pub fn reorder(e: &mut Edit, id: &str, slot: Slot) -> Result<()> {
    reorder_row(e, Table::Note, id, slot)
}

pub fn delete(e: &mut Edit, id: &str) -> Result<()> {
    Ok(e.delete(Table::Note, id)?)
}

/// Gives the note a new text, as an editor does that has shown the whole of the old one.
pub fn set_text(e: &mut Edit, id: &str, text: &str) -> Result<()> {
    set_body(e, id, unix(text))
}

/// Adds `text` at the end, on a line of its own.
pub fn append(e: &mut Edit, id: &str, text: &str) -> Result<()> {
    let (mut body, text) = (unix(&body(e, id)?), unix(text));
    if !text.is_empty() && !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    set_body(e, id, body + &text)
}

/// Adds another note's text at the end, with an empty line in between.
pub(super) fn append_part(e: &mut Edit, id: &str, part: &str) -> Result<()> {
    let (mut body, part) = (unix(&body(e, id)?), unix(part));
    while !body.is_empty() && !body.ends_with("\n\n") {
        body.push('\n');
    }
    set_body(e, id, body + &part)
}

/// Replaces `passage`, which must occur exactly once, so that no other place than the one that was meant changes. How
/// lines end does not count. A large passage needs a draft when the change is made directly.
pub fn replace(e: &mut Edit, id: &str, passage: &str, with: &str) -> Result<()> {
    let body = unix(&body(e, id)?);
    if passage.is_empty() {
        return Err(Refusal::invalid("passage").into());
    }
    let (sought, with) = (unix(passage), unix(with));
    let places = occurrences(&body, &sought);
    match places[..] {
        [] => Err(Refusal::not_found("passage", passage).into()),
        [at] => {
            if is_large(&sought, &body) {
                e.require_preview()?;
            }
            set_body(e, id, [&body[..at], &with, &body[at + sought.len()..]].concat())
        }
        _ => Err(Refusal::Ambiguous { field: "passage".into(), count: places.len() }.into()),
    }
}

/// Whether the person should see it first when `passage` of the text `body` is replaced.
fn is_large(passage: &str, body: &str) -> bool {
    let (part, whole) = (passage.chars().count(), body.chars().count());
    passage.len() > PASSAGE_DIRECT || whole > SHORT_TEXT && part * 2 > whole
}

/// Replaces `count` lines from line `first` on, counted from 1, and returns how many lines the note has then. The lines
/// must be there, so that nobody replaces some they have not read; only an empty note takes any text as its first line.
/// An empty `text` removes them. When the change is made directly, it needs a draft.
///
/// A line that is too long for one argument of a tool is refused, because nobody can have read it whole and sent it back.
/// [`replace`] changes such a line piece by piece.
pub fn rewrite(e: &mut Edit, id: &str, first: usize, count: usize, text: &str) -> Result<usize> {
    let (body, mut text) = (unix(&body(e, id)?), unix(text));
    e.require_preview()?;
    let lines: Vec<&str> = body.split_inclusive('\n').collect();
    let start = first.checked_sub(1).filter(|start| *start < lines.len().max(1)).ok_or_else(|| Refusal::invalid("first"))?;
    let end = start.checked_add(count).filter(|end| count > 0 && *end <= lines.len().max(1)).ok_or_else(|| Refusal::invalid("count"))?;
    let end = end.min(lines.len());
    if let Some(n) = lines[start..end].iter().position(|line| sent(line) > DEFAULT_MARKDOWN_BYTES) {
        return Err(Refusal::LongLine { field: "first".into(), at: first + n }.into());
    }
    if lines[start..end].last().is_some_and(|line| line.ends_with('\n')) && !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let body = [&lines[..start].concat(), &text, &lines[end..].concat()].map(String::as_str).concat();
    let total = body.split_inclusive('\n').count();
    set_body(e, id, body)?;
    Ok(total)
}

/// The bytes a line takes as an argument, which is JSON.
fn sent(line: &str) -> usize {
    serde_json::Value::from(line.trim_end_matches('\n')).to_string().len()
}

/// Some lines of a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines {
    /// Exactly as stored, line breaks included, so a part of it can be a passage for [`replace`].
    pub text: String,
    /// The number of the first line in `text`, counted from 1.
    pub first: usize,
    /// How many lines the whole note has.
    pub total: usize,
}

/// Reads up to `count` lines from line `first` on, counted from 1. Behind the end there is no text, but the total.
pub fn read(r: &Reader, id: &str, first: usize, count: usize) -> Result<Lines> {
    let body = body(r, id)?;
    let skipped = first.checked_sub(1).ok_or_else(|| Refusal::invalid("first"))?;
    let lines = || body.split_inclusive('\n');
    Ok(Lines { text: lines().skip(skipped).take(count).collect(), first, total: lines().count() })
}

/// Where `passage` begins in `text`, also where two occurrences share characters.
fn occurrences(text: &str, passage: &str) -> Vec<usize> {
    text.char_indices().map(|(at, _)| at).filter(|at| text[*at..].starts_with(passage)).collect()
}

fn body(r: &Reader, id: &str) -> Result<String> {
    Ok(r.need(Table::Note, id)?["body"].as_str().unwrap_or_default().to_string())
}

fn set_body(e: &mut Edit, id: &str, body: String) -> Result<()> {
    Ok(e.update(Table::Note, id, columns([("body", body.into())]))?)
}

fn clean(title: &str) -> Result<String> {
    Ok(clean_name(title, TITLE_MAX).map_err(|fault| Refusal::name("title", fault))?)
}
