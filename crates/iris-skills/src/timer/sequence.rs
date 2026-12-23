//! Timer sequences: steps that run one after the other as one timer. How they move is in `iris_core::sequence`; here is
//! how one is started and skipped, and how it is told to the user and to the model.

use super::names::{label, same_name};
use super::{running, take_back};
use crate::data;
use iris_core::actions::Args;
use iris_core::sequence::{self, Limit};
use iris_core::text::capitalise;
use iris_core::time::{describe_duration, scan_duration};
use iris_core::{lengths, ring, Card, Cx, Entry, EntryKind, HostError, Reply, Ring, Sequence, Step};
use serde_json::{json, Value};

/// `timer.sequence`: starts the steps the model names, as one timer. Steps beyond the limits are refused, never cut.
pub(super) fn start(cx: &mut Cx, args: &Args) -> Reply {
    let step = |s: &Args| Step { name: s.text("name").map(capitalise).unwrap_or_default(), duration_ms: s.int("seconds").unwrap_or(0) * 1000, wait: s.flag("wait").unwrap_or(false) };
    let steps: Vec<Step> = args.objects("steps").iter().map(step).collect();
    let rounds = args.int("rounds").and_then(|n| u32::try_from(n).ok()).unwrap_or(1);
    let asked = (steps.len() as i64 * i64::from(rounds), steps.iter().map(|s| s.duration_ms / 1000).sum::<i64>() * i64::from(rounds));
    let sequence = match Sequence::new(steps, rounds) {
        Ok(sequence) => sequence,
        Err(limit) => return refused(cx, limit, asked),
    };
    let now = cx.now_ms();
    let title = args.text("label").map_or_else(|| cx.msg("sequence_name", &[]), capitalise);
    let mut entry = Entry::new(cx.new_id(), EntryKind::Timer, title, now, &cx.host.zone());
    entry.sequence = Some(sequence.clone());
    entry.play(0, now);
    cx.store.put(entry.clone());
    let ring = ring::plan(cx.host, &entry);
    if let Ring::Silent(error) = &ring {
        let key = if *error == HostError::Denied { "sequence_not_set_denied" } else { "sequence_not_set" };
        return take_back(cx, &entry.id, error, cx.msg(key, &[]));
    }
    let length = describe_duration(sequence.length_ms() / 1000, cx.lang);
    let said = cx.msg("sequence_set", &[("name", &entry.title), ("steps", &sequence.played().to_string()), ("duration", &length)]);
    let text = ring.told(said, |key| cx.msg(key, &[]));
    let steps: Vec<Value> = sequence.steps.iter().map(|s| data::known(json!({"name": name(s), "seconds": s.duration_ms / 1000, "wait": s.wait.then_some(true)}))).collect();
    let data = json!({
        "label": label(cx, &entry), "steps": steps, "rounds": (sequence.rounds > 1).then_some(sequence.rounds),
        "seconds": sequence.length_ms() / 1000, "ends_at": ends_at(cx, &entry, &sequence),
    });
    Reply::done(text).with_data(data::with(data::known(data), ring.facts())).with_card(Card::Timer { entry })
}

/// Steps that make no sequence: nothing is started, and the model learns what was asked for and what goes. `asked`: the
/// steps and the seconds over all rounds.
fn refused(cx: &Cx, limit: Limit, asked: (i64, i64)) -> Reply {
    let (code, data) = match limit {
        Limit::TooFewSteps => ("too_few_steps", json!({"min_steps": sequence::MIN_STEPS})),
        Limit::TooManySteps => ("too_many_steps", json!({"steps": asked.0, "max_steps": sequence::MAX_PLAYED})),
        Limit::StepLength => ("step_length", json!({"min_seconds": sequence::MIN_STEP_MS / 1000, "max_seconds": sequence::MAX_LENGTH_MS / 1000})),
        Limit::TooLong => ("too_long", json!({"seconds": asked.1, "max_seconds": sequence::MAX_LENGTH_MS / 1000})),
    };
    Reply::failed(cx.msg("sequence_limits", &[])).with_error(code, data)
}

/// Whether the sentence names several lengths of time or a number of rounds. One timer would not be what was asked for,
/// and which steps are meant only a model can tell.
pub(super) fn asked_for(cx: &Cx, tokens: &[&str]) -> bool {
    let rounds = |pair: &[&str]| cx.lang.number(pair[0]).is_some() && cx.list("rounds").iter().any(|w| w == pair[1]);
    lengths::separate(tokens, cx.lang) > 1 || tokens.windows(2).any(rounds) || share_a_unit(cx, tokens)
}

/// "10, dann 5 Minuten": a number without a unit, and after "then" a length that has one.
fn share_a_unit(cx: &Cx, tokens: &[&str]) -> bool {
    let then = |i: usize| tokens.get(i).is_some_and(|t| cx.list("then").iter().any(|w| w == t));
    let and = |i: usize| tokens.get(i).is_some_and(|t| cx.lang.time.and_words.iter().any(|w| w == t));
    let number_before = |i: usize| cx.lang.number(tokens[i]).is_some() && (then(i + 1) || (and(i + 1) && then(i + 2)));
    (0..tokens.len()).any(|i| number_before(i) && lengths::separate(&tokens[i + 1..], cx.lang) > 0)
}

/// What is said to several lengths, or to the wish for a sequence: that a model is needed (`key` says it), or that none
/// was started when the sentence asked for just that.
pub(super) fn not_offline(cx: &Cx, key: &str) -> Reply {
    let but = cx.utt.tokens.iter().any(|t| cx.list("but").contains(&t.norm));
    if !but && cx.expr("none_of_several").is_some_and(|re| re.is_match(&cx.utt.norm)) {
        return Reply::done(cx.msg("left_out", &[]));
    }
    Reply::failed(cx.msg(key, &[]))
}

/// The sentence speaks of a sequence by that word.
pub(super) fn is_meant(cx: &Cx) -> bool {
    cx.utt.tokens.iter().any(|t| cx.list("sequence").contains(&t.norm))
}

/// Whether something is left of the sentence besides a length of time and the words of a command: a name, perhaps.
pub(super) fn names_something(cx: &Cx) -> bool {
    let norms = cx.utt.norms();
    let used = scan_duration(&norms, cx.lang).map_or_else(|| vec![false; norms.len()], |(_, used)| used);
    let command = |word: &str| ["noise", "commands", "sequence", "all"].iter().any(|list| cx.list(list).iter().any(|w| w == word));
    norms.iter().zip(used).any(|(word, used)| !used && cx.lang.number(word).is_none() && !command(word))
}

pub(super) fn all_running(cx: &Cx) -> Vec<Entry> {
    running(cx).into_iter().filter(|t| t.sequence.is_some()).collect()
}

/// The sentence says the name of one of the steps, as words of their own. A name that is also a word of a
/// command ("Pause") does not count: "Pause den Timer" means no step.
pub(super) fn names_step(cx: &Cx, timer: &Entry, said: &str) -> bool {
    let said = format!(" {said} ");
    let named = |step: &Step| {
        let name = step.name.to_lowercase();
        !name.is_empty() && !cx.list("commands").contains(&name) && said.contains(&format!(" {name} "))
    };
    timer.sequence.as_ref().is_some_and(|s| s.steps.iter().any(named))
}

/// A step has exactly this name.
pub(super) fn has_step(timer: &Entry, name: &str) -> bool {
    timer.sequence.as_ref().is_some_and(|s| s.steps.iter().any(|step| same_name(&step.name, name)))
}

/// The timer's name; for a sequence also where it stands: "Kochen (Nudeln, Schritt 1 von 2)".
pub(super) fn place(cx: &Cx, timer: &Entry) -> String {
    let Some(s) = &timer.sequence else { return timer.title.clone() };
    let count = |key: &str, n: String, of: String| cx.msg(key, &[("n", &n), ("of", &of)]);
    let round = (s.rounds > 1).then(|| count("place_round", s.round().to_string(), s.rounds.to_string()));
    let parts = [name(s.step()).map(str::to_string), Some(count("place_step", s.step_number().to_string(), s.steps.len().to_string())), round];
    format!("{} ({})", timer.title, parts.into_iter().flatten().collect::<Vec<_>>().join(", "))
}

/// What is left of a sequence, as a sentence.
pub(super) fn left(cx: &Cx, timer: &Entry, sequence: &Sequence) -> String {
    let name = place(cx, timer);
    if timer.waits() {
        return cx.msg("waiting", &[("name", &name)]);
    }
    let step = cx.msg("left_named", &[("name", &name), ("left", &describe_duration(data::left_seconds(cx, timer), cx.lang))]);
    match whole_left(cx, timer, sequence).filter(|_| sequence.ahead_ms() > 0) {
        Some(secs) => format!("{step} {}", cx.msg("left_in_all", &[("left", &describe_duration(secs, cx.lang))])),
        None => step,
    }
}

/// A sequence as a language model sees it. `left_seconds` and `ends_at` are of the whole, as for a plain timer, and
/// missing while the user is still needed on the way; those of the step stand in `step`.
pub(super) fn fact(cx: &Cx, timer: &Entry, sequence: &Sequence) -> Value {
    let runs = timer.remaining_ms == 0 && !timer.waits();
    let step = data::known(json!({
        "number": sequence.step_number(), "of": sequence.steps.len(), "name": name(sequence.step()),
        "left_seconds": (!timer.waits()).then(|| data::left_seconds(cx, timer)),
        "ends_at": timer.due_at.filter(|_| runs).and_then(|at| data::local(cx, at)),
    }));
    data::known(json!({
        "label": label(cx, timer), "step": step,
        "round": (sequence.rounds > 1).then(|| json!({"number": sequence.round(), "of": sequence.rounds})),
        "left_seconds": whole_left(cx, timer, sequence), "ends_at": ends_at(cx, timer, sequence),
        "paused": (timer.remaining_ms > 0).then_some(true), "waiting": timer.waits().then_some(true),
    }))
}

/// Skipped past the last step: the sequence is over and gone.
pub(super) fn finish(cx: &mut Cx, timer: &Entry) -> Reply {
    cx.host.unschedule(&timer.id);
    cx.store.delete(&timer.id);
    let data = data::known(json!({"label": label(cx, timer), "finished": true}));
    Reply::done(cx.msg("finished", &[("name", &timer.title)])).with_data(data)
}

fn name(step: &Step) -> Option<&str> {
    (!step.name.is_empty()).then_some(step.name.as_str())
}

/// Seconds to the end, unless the user is needed before: nobody knows then how long it takes.
fn whole_left(cx: &Cx, timer: &Entry, sequence: &Sequence) -> Option<i64> {
    (!sequence.will_wait()).then(|| data::left_seconds(cx, timer) + sequence.ahead_ms() / 1000)
}

fn ends_at(cx: &Cx, timer: &Entry, sequence: &Sequence) -> Option<String> {
    let due = timer.due_at.filter(|_| timer.remaining_ms == 0 && !sequence.will_wait())?;
    data::local(cx, due + sequence.ahead_ms())
}
