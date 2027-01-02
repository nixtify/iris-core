//! The skills Iris ships with.
//!
//! Each skill is a Rust type for the logic and a directory `data/<skill>/` for everything
//! else: `skill.toml` (intents, capabilities) and one file per language (patterns, word lists,
//! replies, training templates). To teach a skill a language, add a file; to add a skill, add a
//! type, a directory and one line in [`all`].

mod choice;
mod clock;
mod convert;
mod data;
mod denied;
mod device;
mod draft;
mod help;
mod lists;
mod meant;
mod notes;
mod proposal;
mod reminder;
mod stopwatch;
mod tags;
mod timer;
mod workspace;

/// What only a phone has: alarms go through its clock app (`modules/alarm` has the profile `mobile` alone).
#[cfg(any(feature = "mobile", not(any(feature = "desktop", feature = "server"))))]
mod alarm;

use iris_core::{Engine, Host, Skill, SkillError, Store, Utterance};
use iris_store::Workspace;
use std::sync::Arc;

#[cfg(any(feature = "mobile", not(any(feature = "desktop", feature = "server"))))]
pub use alarm::Alarm;
pub use clock::Clock;
pub use convert::{convert, Convert};
pub use device::Device;
pub use draft::Drafts;
pub use help::Help;
pub use lists::Lists;
pub use notes::Notes;
pub use proposal::{proposal, Proposal};
pub use reminder::Reminder;
pub use stopwatch::Stopwatch;
pub use tags::Tags;
pub use timer::Timer;

/// Every built-in skill. Those of the core's own notes, lists, tags and drafts have no workspace yet ([`open_workspace`]).
pub fn all() -> Vec<Box<dyn Skill>> {
    let mut skills: Vec<Box<dyn Skill>> = vec![Box::new(Reminder::default()), Box::new(Lists::default()), Box::new(Notes::default()), Box::new(Tags::default()), Box::new(Drafts::default()), Box::new(Timer)];
    #[cfg(any(feature = "mobile", not(any(feature = "desktop", feature = "server"))))]
    skills.push(Box::new(Alarm));
    skills.extend::<[Box<dyn Skill>; 5]>([Box::new(Clock), Box::new(Device), Box::new(Stopwatch), Box::new(Convert), Box::new(Help)]);
    skills
}

/// An engine with all built-in skills registered.
pub fn engine(host: Arc<dyn Host>, store: Arc<dyn Store>) -> Result<Engine, SkillError> {
    let mut engine = Engine::new(host, store);
    for skill in all() {
        engine.register(skill)?;
    }
    Ok(engine)
}

/// Gives the engine the core's own notes, lists and tags. "Undo" reaches back to what the agent did there since `began_ms`.
pub fn open_workspace(engine: &mut Engine, workspace: Arc<Workspace>, began_ms: i64) -> Result<(), SkillError> {
    engine.register(Box::new(Notes::over(workspace.clone())))?;
    engine.register(Box::new(Lists::over(workspace.clone())))?;
    engine.register(Box::new(Reminder::over(workspace.clone())))?;
    engine.register(Box::new(Tags::over(workspace.clone())))?;
    engine.register(Box::new(Drafts::over(workspace.clone())))?;
    engine.set_workspace(workspace, began_ms);
    Ok(())
}

/// How many tokens the longest of `phrases` covers at position `at` of `tokens` (indexes into `utt`).
fn phrase_len(utt: &Utterance, tokens: &[usize], at: usize, phrases: &[String]) -> usize {
    phrases
        .iter()
        .filter_map(|p| {
            let words: Vec<&str> = p.split(' ').collect();
            let fits = tokens.len() >= at + words.len() && words.iter().enumerate().all(|(k, w)| utt.tokens[tokens[at + k]].norm == *w);
            fits.then_some(words.len())
        })
        .max()
        .unwrap_or(0)
}

/// Removes `drop` phrases anywhere, then `lead` phrases from the front and `trail` phrases from the end until none is left.
pub(crate) fn strip(utt: &Utterance, mut tokens: Vec<usize>, drop: &[String], lead: &[String], trail: &[String]) -> Vec<usize> {
    let mut i = 0;
    while i < tokens.len() {
        match phrase_len(utt, &tokens, i, drop) {
            0 => i += 1,
            n => {
                tokens.drain(i..i + n);
            }
        }
    }
    loop {
        let n = phrase_len(utt, &tokens, 0, lead);
        if n == 0 {
            break;
        }
        tokens.drain(..n);
    }
    'outer: loop {
        for phrase in trail {
            let words: Vec<&str> = phrase.split(' ').collect();
            if tokens.len() >= words.len() && words.iter().enumerate().all(|(k, w)| utt.tokens[tokens[tokens.len() - words.len() + k]].norm == *w) {
                tokens.truncate(tokens.len() - words.len());
                continue 'outer;
            }
        }
        break;
    }
    tokens
}

pub(crate) fn join(utt: &Utterance, tokens: &[usize]) -> String {
    iris_core::text::capitalise(&tokens.iter().map(|i| utt.tokens[*i].orig.as_str()).collect::<Vec<_>>().join(" "))
}

/// The entry a sentence names: the one whose whole title was said (the longest when several), or else the
/// only one that shares the most words with it ("Lösche die Erinnerung Müll" names "Müll rausbringen").
/// Only words of four letters or more, or with a digit, count. `None` when no entry or several fit equally.
pub(crate) fn named<'a>(items: &'a [iris_core::Entry], said: &str) -> Option<&'a iris_core::Entry> {
    // a sentence has no punctuation at its words, so "Mathe: Übung 4" is looked for as "mathe übung 4"; as whole words, or
    // "Teewurst" would name "Tee"
    let sentence = format!(" {said} ");
    let whole = items.iter().map(|e| (e, Utterance::words(&e.title).join(" "))).filter(|(_, title)| !title.is_empty() && sentence.contains(&format!(" {title} ")));
    // of two that sound the same, the one that is written as it was said
    if let Some((whole, _)) = whole.max_by_key(|(e, title)| (title.len(), said.contains(&e.title.to_lowercase()))) {
        return Some(whole);
    }
    let words: Vec<&str> = said.split(' ').filter(|w| w.chars().count() >= 4 || w.chars().any(|c| c.is_ascii_digit())).collect();
    let score = |e: &iris_core::Entry| {
        let title = e.title.to_lowercase();
        title.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty() && words.contains(t)).count()
            // a word said in part of a compound counts too: "Zahn" names "Zahnarzt"
            + title.split(|c: char| !c.is_alphanumeric()).filter(|t| !words.contains(t) && said.split(' ').any(|w| w.chars().count() >= 4 && t.starts_with(w))).count()
    };
    let best = items.iter().map(score).max().filter(|n| *n > 0)?;
    let mut top = items.iter().filter(|e| score(e) == best);
    let one = top.next()?;
    top.next().is_none().then_some(one)
}

/// Why a typed action did not find its entry.
pub(crate) enum Miss {
    /// No entry has that title.
    None,
    /// These entries fit: nothing is changed.
    Several(Vec<iris_core::Entry>),
}

/// The entry an action names by title: the one whose title is exactly `title` (any case), or else the one that is the
/// same but for its [`bare`] form, otherwise the only one that contains it. A title that fits several entries is
/// `Several`: a typed action never guesses.
pub(crate) fn by_title<'a>(items: &'a [iris_core::Entry], title: &str) -> Result<&'a iris_core::Entry, Miss> {
    let (want, bare_want) = (title.trim().to_lowercase(), bare(title));
    let fitting = |fits: &dyn Fn(&str) -> bool| items.iter().filter(|e| fits(&e.title)).collect::<Vec<_>>();
    let mut pool = fitting(&|t| t.trim().to_lowercase() == want);
    // a title of punctuation alone has no bare form that could name anything
    if pool.is_empty() && !bare_want.is_empty() {
        pool = fitting(&|t| bare(t) == bare_want);
        if pool.is_empty() {
            pool = fitting(&|t| bare(t).contains(&bare_want));
        }
    }
    match pool.as_slice() {
        [] => Err(Miss::None),
        [one] => Ok(one),
        several => Err(Miss::Several(several.iter().map(|e| (*e).clone()).collect())),
    }
}

/// A title as it is compared: lower case, single spaces, without quotes around it and punctuation after it. A model
/// repeats a title with or without them ("Müll." for "Müll").
fn bare(title: &str) -> String {
    let quote = |c: char| matches!(c, '"' | '“' | '”' | '„' | '\'' | '‚' | '‘' | '’' | '«' | '»' | ' ');
    let words = title.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    words.trim_start_matches(quote).trim_end_matches(|c| quote(c) || matches!(c, '.' | '!' | '?' | ',' | ';' | ':' | '…')).to_string()
}
