//! The sentences about notes that need no language model: write one down, read them out, delete one or all. A note that
//! is dictated goes into the inbox; the others are found wherever they lie.

use super::delete::state;
use super::spoken::{self, Spoken};
use crate::denied::{self, refused, Does};
use crate::workspace::{Access, Outcome};
use crate::{join, strip};
use iris_core::{Card, Cx, Entry, EntryKind, Reply, Utterance};
use iris_store::notes::{self, note, Note};
use serde_json::json;

/// How much of a dictated text is kept.
const DICTATED: usize = 500;
/// So many notes are read out; of more, those changed last.
const READ_OUT: usize = 20;

pub(super) fn handle(store: &Access, intent: &str, cx: &mut Cx) -> Outcome<Option<Reply>> {
    Ok(Some(match intent {
        denied::UNSURE => return Ok(denied::answered(cx)),
        // "Notier das nicht": what is noted down may have a "not" in it, the request may not
        "add" if cx.expr("not_added").is_some_and(|re| re.is_match(&cx.utt.norm)) => Reply::done(cx.msg("left_alone", &[])),
        "add" => {
            let tokens: Vec<usize> = (denied::leading_no(cx)..cx.utt.len()).collect();
            let kept = strip(cx.utt, tokens, cx.list("drop"), cx.list("lead"), cx.list("trail"));
            let norm = kept.iter().map(|i| cx.utt.tokens[*i].norm.as_str()).collect::<Vec<_>>().join(" ");
            if kept.is_empty() || cx.list("placeholder").contains(&norm) {
                cx.ask("add.text", json!({}));
                return Ok(Some(Reply::question(cx.msg("ask_text", &[]))));
            }
            save(store, cx, join(cx.utt, &kept))?
        }
        "add.text" if cx.lang.dialog.is_done(&cx.utt.norm) => return Ok(denied::answered(cx)),
        "add.text" => {
            let all: Vec<usize> = (0..cx.utt.len()).collect();
            save(store, cx, join(cx.utt, &all))?
        }
        "read" => read(store, cx)?,
        "remove" | "remove.which" => remove(store, cx, intent == "remove.which")?,
        "remove.confirm" => return spoken::answered(store, cx),
        "clear.confirm" => clear_confirmed(store, cx)?,
        _ => return Ok(None),
    }))
}

fn save(store: &Access, cx: &mut Cx, text: String) -> Outcome<Reply> {
    let text: String = text.chars().take(DICTATED).collect();
    let title = notes::title_of(&text).unwrap_or_else(|| cx.lang.messages.get("export.untitled", &[]));
    // a long one goes on in the text, which then has all of it
    let body = if title == text { "" } else { text.as_str() };
    let inbox = store.inbox(cx)?;
    store.write(cx, |e| note::create(e, inbox.as_deref(), &title, body))?;
    Ok(Reply::done(cx.msg("added", &[("text", &text)])))
}

/// A note as it was when the user was asked about it: what says something else at the yes is not what they said yes to.
pub(super) fn as_asked(note: &Note, text: &str) -> String {
    format!("{} {}", note.id, state(&(&note.title, text)))
}

/// What stands behind the id in [`as_asked`]: the same for two notes that say the same.
fn says(asked: &str) -> &str {
    asked.split_once(' ').map_or(asked, |(_, says)| says)
}

/// Every note as the cards and the matching of names know things, the one written first at the beginning, each with
/// [`as_asked`]. The title is what one would read out: a title that was cut goes on.
fn entries(store: &Access, cx: &Cx) -> Outcome<Vec<(Entry, String)>> {
    let mut notes = store.read(cx, notes::all)?;
    notes.sort_by_key(|(note, _)| note.created_at);
    let zone = cx.host.zone();
    let entry = |(note, text): (Note, String)| {
        let asked = as_asked(&note, &text);
        let cut = notes::title_of(&text).is_some_and(|title| title == note.title);
        let title = text.lines().map(str::trim).find(|line| cut && !line.is_empty()).map_or(note.title, str::to_string);
        (Entry::new(note.id, EntryKind::Note, title, note.created_at, &zone), asked)
    };
    Ok(notes.into_iter().map(entry).collect())
}

fn read(store: &Access, cx: &mut Cx) -> Outcome<Reply> {
    let mut items: Vec<Entry> = entries(store, cx)?.into_iter().map(|(note, _)| note).collect();
    if items.is_empty() {
        return Ok(Reply::done(cx.msg("none", &[])));
    }
    let count = items.len();
    let items = items.split_off(count.saturating_sub(READ_OUT));
    let titles = items.iter().map(|e| e.title.clone()).collect::<Vec<_>>().join(", ");
    let key = if count > READ_OUT { "read_latest" } else { "read" };
    Ok(Reply::done(cx.messages.plural(key, count as i64, &[("items", &titles)])).with_card(card(cx, items)))
}

pub(super) fn card(cx: &Cx, items: Vec<Entry>) -> Card {
    Card::Entries { title: cx.msg("card_title", &[]), items }
}

fn remove(store: &Access, cx: &mut Cx, answering: bool) -> Outcome<Reply> {
    let (notes, asked): (Vec<Entry>, Vec<String>) = entries(store, cx)?.into_iter().unzip();
    let as_now = |note: &Entry| notes.iter().zip(&asked).find(|(n, _)| n.id == note.id).map(|(_, asked)| asked.as_str()).unwrap_or_default();
    if notes.is_empty() {
        return Ok(Reply::done(cx.msg("none", &[])));
    }
    if let Some(reply) = crate::denied::exception(cx, &notes) {
        return Ok(reply);
    }
    if let Some(reply) = refused(cx, Does::End, &words_of_names(cx, &notes)) {
        return Ok(reply);
    }
    if cx.utt.tokens.iter().any(|t| cx.list("all").contains(&t.norm)) {
        cx.ask("clear.confirm", json!({"asked": asked}));
        return Ok(Reply::question(cx.messages.plural("confirm_all", notes.len() as i64, &[])));
    }
    let matching = match spoken::find(cx, &notes, |a, b| says(as_now(a)) == says(as_now(b))) {
        Spoken::Certain(note) => {
            store.write(cx, |e| note::delete(e, &note.id))?;
            return Ok(Reply::done(cx.msg("removed", &[("title", &note.title)])));
        }
        Spoken::Perhaps(note) => {
            let asked = as_now(&note).to_string();
            return Ok(spoken::ask(cx, note, asked));
        }
        Spoken::Several(matching) => matching,
    };
    if answering {
        let none = matching.is_empty();
        return Ok(Reply::failed(if none { cx.msg("not_found", &[]) } else { cx.lang.messages.get("action_unclear", &[]) }));
    }
    cx.ask("remove.which", json!({}));
    Ok(Reply::question(cx.msg("ask_which", &[])).with_card(card(cx, if matching.is_empty() { notes } else { matching })))
}

/// Which words of the sentence are part of a note's name. A "not" is, where it stands beside the same word in the note, so
/// "Lösche die Notiz Garage nicht" leaves the garage alone.
fn words_of_names(cx: &Cx, notes: &[Entry]) -> Vec<bool> {
    let said = cx.utt.norms();
    let titles: Vec<Vec<String>> = notes.iter().map(|n| Utterance::words(&n.title)).collect();
    let pair = |at: usize| titles.iter().any(|t| t.windows(2).any(|two| said[at..].starts_with(&[two[0].as_str(), two[1].as_str()])));
    let of_name = |i: usize| match cx.lang.negation.word.0.is_match(said[i]) {
        true => pair(i) || (i > 0 && pair(i - 1)),
        false => titles.iter().flatten().any(|word| word == said[i]),
    };
    (0..said.len()).map(of_name).collect()
}

/// Deletes the notes that were there at the question, as they were; one that came or was changed since then stays.
fn clear_confirmed(store: &Access, cx: &mut Cx) -> Outcome<Reply> {
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return Ok(Reply::done(cx.msg("kept", &[])));
    }
    let asked: Vec<String> = serde_json::from_value(cx.state["asked"].clone()).unwrap_or_default();
    let count = store.write(cx, |e| {
        let there: Vec<String> = notes::all(e)?.into_iter().filter(|(note, text)| asked.contains(&as_asked(note, text))).map(|(note, _)| note.id).collect();
        there.iter().try_for_each(|id| note::delete(e, id))?;
        Ok(there.len())
    })?;
    Ok(Reply::done(cx.messages.plural("deleted_all", count as i64, &[])))
}
