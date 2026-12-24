//! Notes: write one down, read them back.

use crate::denied::{self, refused, Does};
use crate::{join, strip};
use iris_core::actions::Args;
use iris_core::{Utterance, Card, Cx, Entry, EntryKind, Reply, Skill};
use serde_json::json;

pub struct Notes;

impl Skill for Notes {
    fn manifest(&self) -> &'static str {
        include_str!("../data/notes/skill.toml")
    }

    fn language(&self, code: &str) -> Option<&'static str> {
        match code {
            "de" => Some(include_str!("../data/notes/de.toml")),
            "en" => Some(include_str!("../data/notes/en.toml")),
            _ => None,
        }
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        Some(match action {
            "note.add" => save(cx, args.text("text")?.to_string()),
            "note.show" => read(cx),
            "note.edit" => {
                let notes = cx.store.all(Some(EntryKind::Note));
                match crate::by_title(&notes, args.text("text")?) {
                    Ok(note) => {
                        let text: String = args.text("new_text")?.chars().take(500).collect();
                        let edited = Entry { title: text.clone(), ..note.clone() };
                        cx.store.put(edited);
                        Reply::done(cx.msg("edited", &[("text", &text)]))
                    }
                    Err(crate::Miss::None) => Reply::failed(cx.msg("not_found", &[])),
                    Err(crate::Miss::Several(_)) => Reply::failed(cx.lang.messages.get("action_unclear", &[])),
                }
            }
            // the agent only gets here after the user confirmed
            "note.clear" => {
                let notes = cx.store.all(Some(EntryKind::Note));
                if notes.is_empty() {
                    return Some(Reply::done(cx.msg("none", &[])));
                }
                for n in &notes {
                    cx.store.delete(&n.id);
                }
                Reply::done(cx.messages.plural("deleted_all", notes.len() as i64, &[]))
            }
            "note.remove" => {
                let notes = cx.store.all(Some(EntryKind::Note));
                match crate::by_title(&notes, args.text("text")?) {
                    Ok(note) => {
                        let note = note.clone();
                        cx.store.delete(&note.id);
                        Reply::done(cx.msg("removed", &[("title", &note.title)]))
                    }
                    Err(crate::Miss::None) => Reply::failed(cx.msg("not_found", &[])),
                    Err(crate::Miss::Several(_)) => Reply::failed(cx.lang.messages.get("action_unclear", &[])),
                }
            }
            _ => return None,
        })
    }

    fn handle(&self, intent: &str, cx: &mut Cx) -> Option<Reply> {
        match intent {
            denied::UNSURE => denied::answered(cx),
            // "Notier das nicht": what is noted down may have a "not" in it, the request may not
            "add" if cx.expr("not_added").is_some_and(|re| re.is_match(&cx.utt.norm)) => Some(Reply::done(cx.msg("left_alone", &[]))),
            "add" => {
                let tokens: Vec<usize> = (denied::leading_no(cx)..cx.utt.len()).collect();
                let kept = strip(cx.utt, tokens, cx.list("drop"), cx.list("lead"), cx.list("trail"));
                let norm = kept.iter().map(|i| cx.utt.tokens[*i].norm.as_str()).collect::<Vec<_>>().join(" ");
                if kept.is_empty() || cx.list("placeholder").contains(&norm) {
                    cx.ask("add.text", json!({}));
                    return Some(Reply::question(cx.msg("ask_text", &[])));
                }
                Some(save(cx, join(cx.utt, &kept)))
            }
            "add.text" if cx.lang.dialog.is_done(&cx.utt.norm) => denied::answered(cx),
            "add.text" => {
                let all: Vec<usize> = (0..cx.utt.len()).collect();
                Some(save(cx, join(cx.utt, &all)))
            }
            "read" => Some(read(cx)),
            "remove" | "remove.which" => Some(remove(cx, intent == "remove.which")),
            "clear.confirm" => Some(clear_confirmed(cx)),
            _ => None,
        }
    }
}

fn read(cx: &mut Cx) -> Reply {
    let items = cx.store.all(Some(EntryKind::Note));
    if items.is_empty() {
        return Reply::done(cx.msg("none", &[]));
    }
    let titles = items.iter().map(|e| e.title.clone()).collect::<Vec<_>>().join(", ");
    Reply::done(cx.messages.plural("read", items.len() as i64, &[("items", &titles)])).with_card(Card::Entries { title: cx.msg("card_title", &[]), items })
}

fn remove(cx: &mut Cx, answering: bool) -> Reply {
    let notes = cx.store.all(Some(EntryKind::Note));
    if notes.is_empty() {
        return Reply::done(cx.msg("none", &[]));
    }
    if let Some(reply) = crate::denied::exception(cx, &notes) {
        return reply;
    }
    // "Lösche die Notiz Garage nicht". A "not" is part of the name where it stands beside the same word in the note
    let said = cx.utt.norms();
    let titles: Vec<Vec<String>> = notes.iter().map(|n| Utterance::words(&n.title)).collect();
    let pair = |at: usize| titles.iter().any(|t| t.windows(2).any(|two| said[at..].starts_with(&[two[0].as_str(), two[1].as_str()])));
    let of_name: Vec<bool> = (0..said.len())
        .map(|i| match cx.lang.negation.word.0.is_match(said[i]) {
            true => pair(i) || (i > 0 && pair(i - 1)),
            false => titles.iter().flatten().any(|w| w == said[i]),
        })
        .collect();
    if let Some(reply) = refused(cx, Does::End, &of_name) {
        return reply;
    }
    if cx.utt.tokens.iter().any(|t| cx.list("all").contains(&t.norm)) {
        cx.ask("clear.confirm", json!({}));
        return Reply::question(cx.messages.plural("confirm_all", notes.len() as i64, &[]));
    }
    // the notes that contain every word the user said besides the verb ("Lösche die Notiz Milch")
    let noise = cx.list("remove_noise");
    let query: Vec<&str> = cx.utt.tokens.iter().map(|t| t.norm.as_str()).filter(|w| !noise.iter().any(|n| n == w)).collect();
    let matching: Vec<Entry> = notes.iter().filter(|n| !query.is_empty() && query.iter().all(|q| n.title.to_lowercase().contains(q))).cloned().collect();
    let hit = if matching.len() == 1 { matching.first().cloned() } else { None };
    if matching.len() > 1 && !answering {
        cx.ask("remove.which", json!({}));
        return Reply::question(cx.msg("ask_which", &[])).with_card(Card::Entries { title: cx.msg("card_title", &[]), items: matching });
    }
    match hit {
        Some(note) => {
            cx.store.delete(&note.id);
            Reply::done(cx.msg("removed", &[("title", &note.title)]))
        }
        None if answering => Reply::failed(cx.msg("not_found", &[])),
        None => {
            cx.ask("remove.which", json!({}));
            Reply::question(cx.msg("ask_which", &[])).with_card(Card::Entries { title: cx.msg("card_title", &[]), items: notes })
        }
    }
}

fn clear_confirmed(cx: &mut Cx) -> Reply {
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return Reply::done(cx.msg("kept", &[]));
    }
    let notes = cx.store.all(Some(EntryKind::Note));
    for n in &notes {
        cx.store.delete(&n.id);
    }
    Reply::done(cx.messages.plural("deleted_all", notes.len() as i64, &[]))
}

fn save(cx: &mut Cx, text: String) -> Reply {
    let now = cx.now_ms();
    let text: String = text.chars().take(500).collect();
    let entry = Entry::new(cx.new_id(), EntryKind::Note, text.clone(), now, &cx.host.zone());
    cx.store.put(entry);
    Reply::done(cx.msg("added", &[("text", &text)]))
}
