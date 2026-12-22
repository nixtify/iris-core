//! Single notes: a title and a Markdown text.

use crate::refusal::{Refusal, Result};
use crate::rows::{columns, reorder_row};
use crate::text::clean_name;
use crate::workspace::{Edit, Reader, Slot, Table};

const TITLE_MAX: usize = 200;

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

/// Adds `text` at the end, on a line of its own.
pub fn append(e: &mut Edit, id: &str, text: &str) -> Result<()> {
    let (mut body, text) = (unix(&body(e, id)?), unix(text));
    if !text.is_empty() && !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    set_body(e, id, body + &text)
}

/// Replaces `passage`, which must occur exactly once, so that no other place than the one that was meant changes. How
/// lines end does not count.
pub fn replace(e: &mut Edit, id: &str, passage: &str, with: &str) -> Result<()> {
    let body = unix(&body(e, id)?);
    if passage.is_empty() {
        return Err(Refusal::invalid("passage").into());
    }
    let (sought, with) = (unix(passage), unix(with));
    let places = occurrences(&body, &sought);
    match places[..] {
        [] => Err(Refusal::not_found("passage", passage).into()),
        [at] => set_body(e, id, [&body[..at], &with, &body[at + sought.len()..]].concat()),
        _ => Err(Refusal::Ambiguous { field: "passage".into(), count: places.len() }.into()),
    }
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

/// The text with `\n` at the end of its lines. A note keeps the `\r\n` it came with until its text changes; from then on
/// it has one form, and a passage fits whichever of the two it was sent with.
fn unix(text: &str) -> String {
    text.replace("\r\n", "\n")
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
