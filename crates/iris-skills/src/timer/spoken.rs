//! Which timers a sentence means that ends, pauses or extends one, and whether it says so beyond doubt. Without a model
//! nobody else would notice the wrong one, so what was said and does not fit counts, unlike in [`super::names::named`].

use super::names::{label, stems};
use super::{apply, remove, running};
use crate::denied::reasons;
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
    let (phrase, beside) = reasons(cx);
    let as_named = |leave_out: &[bool]| {
        let kept = cx.utt.norms().into_iter().zip(leave_out).filter(|(_, out)| !**out).flat_map(|(word, _)| words(word));
        let named = |said: Vec<String>| said.into_iter().map(|word| as_in_a_name(cx, word, &own)).collect::<Vec<_>>();
        (named(kept.collect()), named(rest(cx, leave_out, &phrase)))
    };
    // what gives only the reason names a timer when the request itself names none
    let (said, rest) = as_named(&beside);
    if !rest.is_empty() || !beside.contains(&true) {
        return fitting(cx, timers, &own, said, rest, answering);
    }
    let (said, rest) = as_named(&vec![false; beside.len()]);
    let about_the_first = rest.iter().any(|word| own[0].contains(word));
    match fitting(cx, timers, &own, said, rest, answering) {
        // "Stopp den Timer, vergiss nicht die Nudeln": which of several is not said
        Spoken::Certain(one) if timers.len() > 1 && one.len() == 1 => Spoken::Perhaps(one[0].clone()),
        Spoken::Certain(_) if timers.len() > 1 => Spoken::Unclear,
        // the only one has no name, or the reason has words about it that are not in its name
        Spoken::Perhaps(only) if timers.len() == 1 && (own[0].is_empty() || about_the_first) => Spoken::Certain(vec![only]),
        found => found,
    }
}

/// The timers whose names, `own`, fit the words of the sentence, `said`, of which `rest` could be a name.
fn fitting(cx: &Cx, timers: &[Entry], own: &[Vec<String>], said: Vec<String>, rest: Vec<String>, answering: bool) -> Spoken {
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
    let every: Vec<Vec<String>> = timers.iter().zip(own).map(|(t, own)| own.iter().cloned().chain(steps(t)).collect()).collect();
    let named = |fits: &dyn Fn(&[String]) -> bool| timers.iter().zip(&every).filter(|(_, name)| fits(name)).map(|(t, _)| t.clone()).collect::<Vec<_>>();
    let full = named(&|name| rest.iter().all(|w| name.contains(w)));
    if full.len() == 1 {
        return Spoken::Certain(full);
    }
    let begins = |a: &str, b: &str| a.chars().count().min(b.chars().count()) >= 2 && (a.starts_with(b) || b.starts_with(a));
    match (named(&|name| rest.iter().any(|w| name.iter().any(|n| begins(w, n)))).as_slice(), timers) {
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
    let mut question = cx.msg(key, &[("name", &timer.title), ("left", &left)]);
    // what a yes does, where it changes the length
    if let Some(secs) = extra.filter(|_| action == "extend") {
        let more = describe_duration(secs.abs(), cx.lang);
        question = format!("{question} {}", cx.msg(if secs < 0 { "then_shorten" } else { "then_extend" }, &[("more", &more)]));
    }
    Reply::question(question)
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
/// A word the language file does not know only leads to a question. Without the words to `leave_out` and those of a `phrase`.
fn rest(cx: &Cx, leave_out: &[bool], phrase: &[bool]) -> Vec<String> {
    let norms = cx.utt.norms();
    let mut used = scan_duration(&norms, cx.lang).map_or_else(|| vec![false; norms.len()], |(_, used)| used);
    used.iter_mut().zip(asides(cx, &norms)).for_each(|(used, aside)| *used |= aside);
    // "Stopp den Timer Ändern" ends one of that name, "Verkürz ihn" has no name in it
    let ending = cx.expr("stops").is_some_and(|re| re.is_match(&cx.utt.norm));
    let lists = ["noise", "commands", "sequence", "all", "change"];
    let command = |word: &str| lists.iter().filter(|list| !(ending && **list == "change")).any(|list| cx.list(list).iter().any(|w| w == word));
    let names = names_despite_command(cx);
    let mut left = Vec::new();
    // a number is one only behind the word for the thing or behind a name: "Timer 2", but not "um 5"
    let mut behind_name = false;
    for (i, word) in norms.iter().enumerate().filter(|(i, _)| !leave_out[*i]) {
        let of_name = !used[i] && !phrase[i] && (names[i] || if cx.lang.number(word).is_some() { behind_name && !command(word) } else { !command(word) });
        if of_name {
            left.extend(words(word).into_iter().filter(|word| names[i] || !command(word)));
        }
        behind_name = of_name || cx.expr("subject").is_some_and(|re| re.is_match(word));
    }
    left
}

/// Which words stand where a name does, although they are also words of a command: "Lösche den Timer Pause".
fn names_despite_command(cx: &Cx) -> Vec<bool> {
    let mut found = vec![false; cx.utt.len()];
    for name in cx.expr("command_as_name").into_iter().flat_map(|re| re.captures_iter(&cx.utt.norm)) {
        let whole = cx.utt.token_range(name.get(0).expect("the whole match").range());
        // "…, Moment" is a word to Iris
        if cx.utt.tokens[whole.start..whole.end - 1].iter().any(|t| t.sep) {
            continue;
        }
        for part in name.iter().skip(1).flatten() {
            found[cx.utt.token_range(part.range())].fill(true);
        }
    }
    found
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
