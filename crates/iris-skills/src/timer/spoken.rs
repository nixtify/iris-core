//! Which timers a sentence means that ends, pauses or extends one, and whether it says so beyond doubt. Without a model
//! nobody else would notice the wrong one, so what was said and does not fit counts, unlike in [`super::names::named`].

use super::names::{label, stems};
use super::{apply, remove, running};
use iris_core::time::{describe_duration, scan_duration};
use iris_core::{Cx, Entry, Reply};
use serde_json::json;

/// What the sentence names among the timers.
pub(super) enum Spoken {
    /// These: every word that could be a name belongs to one of theirs, or none was said and only one timer runs.
    Certain(Vec<Entry>),
    /// Most likely this one, but something was said that is not in its name.
    Perhaps(Entry),
    /// None, or several as well as each other.
    Unclear,
}

/// The timers among `timers` that the sentence means. `answering` "which one?": the only timer is not offered again when
/// the answer has another name.
pub(super) fn find(cx: &Cx, timers: &[Entry], answering: bool) -> Spoken {
    let own: Vec<Vec<String>> = timers.iter().map(|t| label(cx, t).map(|l| words(&l)).unwrap_or_default()).collect();
    let as_named = |said: Vec<String>| said.into_iter().map(|word| as_in_a_name(cx, word, &own)).collect::<Vec<_>>();
    let (said, rest) = (as_named(words(&cx.utt.norm)), as_named(rest(cx)));
    // said as a whole, and not only as a part of a longer name that was said as well
    let whole = |name: &[String]| !name.is_empty() && said.windows(name.len()).any(|part| part == name);
    let longer = |name: &[String]| own.iter().any(|o| o.len() > name.len() && whole(o) && o.windows(name.len()).any(|part| part == name));
    let stem = |word: &str, i: usize| own[i].first().is_some_and(|first| stems(cx, word).any(|stem| first.starts_with(stem)));
    let hits: Vec<usize> = (0..timers.len()).filter(|&i| (whole(&own[i]) && !longer(&own[i])) || said.iter().any(|w| stem(w, i))).collect();
    if !hits.is_empty() && rest.iter().all(|w| hits.iter().any(|&i| own[i].contains(w) || stem(w, i))) {
        return Spoken::Certain(hits.iter().map(|&i| timers[i].clone()).collect());
    }
    if rest.is_empty() {
        return if timers.len() == 1 { Spoken::Certain(timers.to_vec()) } else { Spoken::Unclear };
    }
    // a word of the name is enough, and so is the name of a step
    let every: Vec<Vec<String>> = timers.iter().zip(&own).map(|(t, own)| own.iter().cloned().chain(steps(t)).collect()).collect();
    let fitting = |fits: &dyn Fn(&[String]) -> bool| timers.iter().zip(&every).filter(|(_, name)| fits(name)).map(|(t, _)| t.clone()).collect::<Vec<_>>();
    let full = fitting(&|name| rest.iter().all(|w| name.contains(w)));
    if full.len() == 1 {
        return Spoken::Certain(full);
    }
    let begins = |a: &str, b: &str| a.chars().count().min(b.chars().count()) >= 2 && (a.starts_with(b) || b.starts_with(a));
    match (fitting(&|name| rest.iter().any(|w| name.iter().any(|n| begins(w, n)))).as_slice(), timers) {
        ([one], _) => Spoken::Perhaps(one.clone()),
        ([], [only]) if !answering => Spoken::Perhaps(only.clone()),
        _ => Spoken::Unclear,
    }
}

/// Asks whether `timer` is meant before `action` is carried out on it.
pub(super) fn ask(cx: &mut Cx, timer: &Entry, action: &str, extra: Option<i64>) -> Reply {
    cx.ask("one.confirm", json!({ "action": action, "seconds": extra, "id": timer.id, "title": timer.title }));
    let left = describe_duration(crate::data::left_seconds(cx, timer), cx.lang);
    let key = if label(cx, timer).is_some() { "confirm_one" } else { "confirm_unnamed" };
    Reply::question(cx.msg(key, &[("name", &timer.title), ("left", &left)]))
}

/// The answer to that question. The yes is for the timer in it: if that one is over or has another name by now, nothing
/// happens. `None` for another sentence, which is then a request of its own.
pub(super) fn answered(cx: &mut Cx) -> Option<Reply> {
    if cx.lang.dialog.is_no(&cx.utt.norm) {
        return Some(Reply::done(cx.msg("left_alone", &[])));
    }
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return None;
    }
    let Some(timer) = running(cx).into_iter().find(|t| cx.state["id"] == t.id && cx.state["title"] == t.title) else {
        return Some(Reply::failed(cx.msg("not_found", &[])));
    };
    let action = cx.state["action"].as_str()?.to_string();
    let extra = cx.state["seconds"].as_i64();
    Some(if action == "cancel" { remove(cx, vec![timer]) } else { apply(cx, timer, &action, extra) })
}

/// The words of the sentence that belong neither to a request about a timer nor to a length of time: a name, perhaps.
/// A word the language file does not know only leads to a question.
fn rest(cx: &Cx) -> Vec<String> {
    let norms = cx.utt.norms();
    let mut used = scan_duration(&norms, cx.lang).map_or_else(|| vec![false; norms.len()], |(_, used)| used);
    used.iter_mut().zip(asides(cx, &norms)).for_each(|(used, aside)| *used |= aside);
    let command = |word: &str| ["noise", "commands", "sequence", "all"].iter().any(|list| cx.list(list).iter().any(|w| w == word));
    let left = norms.iter().zip(used).filter(|(word, used)| !used && cx.lang.number(word).is_none() && !command(word));
    left.flat_map(|(word, _)| words(word)).filter(|word| !command(word)).collect()
}

/// Which words belong to a phrase that says nothing about a timer: "alles klar", "brauche ich nicht mehr".
fn asides(cx: &Cx, norms: &[&str]) -> Vec<bool> {
    let mut found = vec![false; norms.len()];
    for aside in cx.list("asides") {
        let aside: Vec<&str> = aside.split(' ').collect();
        for at in 0..(norms.len() + 1).saturating_sub(aside.len()) {
            if norms[at..at + aside.len()] == aside[..] {
                found[at..at + aside.len()].fill(true);
            }
        }
    }
    found
}

/// Whether the sentence asks for all timers.
pub(super) fn all(cx: &Cx) -> bool {
    let norms = cx.utt.norms();
    norms.iter().zip(asides(cx, &norms)).any(|(word, aside)| !aside && cx.list("all").iter().any(|all| all == word))
}

/// `word` as it stands in one of `names` when only its ending differs: "Nudeln" for a timer that was set as "Nudeltimer".
/// A word that is in a name as it was said stays as it is.
fn as_in_a_name(cx: &Cx, word: String, names: &[Vec<String>]) -> String {
    let stem = |a: &str, b: &str| a.chars().count() >= 3 && b.strip_prefix(a).is_some_and(|end| cx.list("name_endings").iter().any(|e| e == end));
    let mut all = names.iter().flatten();
    if all.clone().any(|name| *name == word) {
        return word;
    }
    all.find(|name| stem(name, &word) || stem(&word, name)).cloned().unwrap_or(word)
}

fn steps(timer: &Entry) -> impl Iterator<Item = String> + '_ {
    timer.sequence.iter().flat_map(|s| &s.steps).flat_map(|step| words(&step.name))
}

/// The words of a text in lower case, whatever stands between them.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}
