//! `iris eval`: measures whether the agent gets a request right. A case (`evals/<name>.toml`, [`case`]) gives the
//! world at the start, what the user says and the state the world must be in at the end; the turn runs through
//! `IrisCore::agent_turn` exactly as in the app, with an eval phone ([`world`]) and the model's answers from a
//! cassette ([`cassette`]). The format and the rule on real runs are in evals/README.md.

pub mod answers;
pub mod case;
pub mod cassette;
pub mod check;
mod cli;
mod interrupt;
pub mod price;
pub mod report;
pub mod school;
#[cfg(feature = "record")]
mod venice;
pub mod world;

pub use cli::main;

use case::{Case, Confirm};
use cassette::{Cassette, Recorder, Replay, Source, Upstream};
use interrupt::Interruptions;
use iris_ffi::IrisCore;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use world::{EvalPhone, State};

/// The only host that gets the API key when recording.
pub const VENICE_HOST: &str = "api.venice.ai";

/// Where the model's answers come from.
pub enum Mode {
    /// From the cassette; no network.
    Replay,
    /// From a hand-built cassette, in order, writing its requests anew as they are now; no network.
    Rebuild,
    /// From a real model, written to the cassette.
    Record(Recording),
}

pub struct Recording {
    pub upstream: Arc<dyn Upstream>,
    pub key: String,
    pub model: String,
    /// What the catalog says about it ([`price::fetch`]). Without a price no cost is shown.
    pub listed: price::Listed,
}

pub struct Settings {
    pub mode: Mode,
    /// The setting for thinking: `auto`, `off`, `on` or a level. `None`: `off` when recording, as in the app; playing
    /// back, the cassette's.
    pub level: Option<String>,
    /// The cassettes of this level have a folder of their own ([`cassette_path`]), because the run compares levels.
    pub apart: bool,
    /// The local network that picks the likely modules, as in the app: its directory and ONNX Runtime.
    pub brain: PathBuf,
    pub library: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Passed,
    Failed,
    /// The case cannot pass with today's tools (its reason); it ran, its checks are reported, it is not counted.
    Pending(String),
    /// The case could not be measured: it does not parse, its cassette is missing or does not match.
    Error(String),
}

pub struct CaseResult {
    pub name: String,
    pub status: Status,
    /// How many checks the case has and how many held; `failures` says what the failed ones found, and which turns
    /// went wrong (a turn that fails is no check, but fails the case).
    pub checks: usize,
    pub met: usize,
    pub failures: Vec<String>,
    /// Requests to the model.
    pub rounds: usize,
    /// Input and output tokens; `None` when a response did not say.
    pub tokens: Option<(u64, u64)>,
    /// USD, when the tokens and the model's price are known.
    pub cost: Option<f64>,
    /// Time to the first text, per turn; only measured when recording.
    pub first_text: Vec<Option<Duration>>,
    pub model: String,
    pub level: String,
    /// What each request said about thinking ([`cassette::sent_level`]).
    pub sent: Vec<Option<String>>,
    pub source: Option<Source>,
}

impl CaseResult {
    fn error(name: &str, message: String) -> Self {
        Self { name: name.into(), status: Status::Error(message), checks: 0, met: 0, failures: Vec::new(), rounds: 0, tokens: None, cost: None, first_text: Vec::new(), model: String::new(), level: String::new(), sent: Vec::new(), source: None }
    }
}

/// The cassette of a case: `cassettes/<name>.json` beside it, or `cassettes/<level>/<name>.json` for a run that compares
/// levels.
pub fn cassette_path(case: &Path, level: Option<&str>) -> PathBuf {
    let stem = case.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    case.parent().unwrap_or(Path::new(".")).join("cassettes").join(level.unwrap_or_default()).join(format!("{stem}.json"))
}

/// Who answers for the model in one case.
enum Host<'a> {
    Replay(Replay),
    Record(Recorder, &'a Recording),
}

impl Host<'_> {
    fn problem(&self) -> Option<String> {
        match self {
            Host::Replay(r) => r.problem(),
            Host::Record(r, _) => r.problem(),
        }
    }
}

/// Runs one case.
pub fn run(name: &str, case_path: &Path, settings: &Settings) -> CaseResult {
    let case = match std::fs::read_to_string(case_path).map_err(|e| format!("{}: {e}", case_path.display())).and_then(|s| Case::parse(&s)) {
        Ok(c) => c,
        Err(e) => return CaseResult::error(name, e),
    };
    let cassette = cassette_path(case_path, settings.level.as_deref().filter(|_| settings.apart));
    let host = match &settings.mode {
        Mode::Replay => match Cassette::load(&cassette) {
            Ok(c) => Host::Replay(Replay::new(c)),
            Err(e) => return CaseResult::error(name, format!("{e}; record one with --record (costs money, agree first) or build one by hand (evals/README.md)")),
        },
        Mode::Rebuild => match Cassette::load(&cassette) {
            Ok(c) if c.source == Source::HandBuilt => Host::Replay(Replay::rebuilding(c)),
            Ok(_) => return CaseResult::error(name, "only a hand-built cassette is rebuilt: a recorded one holds a model's answers to exactly its requests, record it again".into()),
            Err(e) => return CaseResult::error(name, e),
        },
        Mode::Record(rec) => Host::Record(Recorder::new(rec.upstream.clone(), rec.key.clone(), VENICE_HOST), rec),
    };
    let (model, level, source, price, (thinks, levels)) = match &host {
        Host::Replay(r) => {
            let c = r.cassette();
            if let Some(level) = settings.level.as_ref().filter(|l| **l != c.level) {
                let stored = if c.level.is_empty() { "none" } else { &c.level };
                return CaseResult::error(name, format!("the cassette holds answers at level {stored}, not {level}: record it at that level"));
            }
            (c.model.clone(), c.level.clone(), c.source, c.price, (c.thinks, c.levels.clone()))
        }
        Host::Record(_, rec) => (rec.model.clone(), settings.level.clone().unwrap_or_else(|| "off".into()), Source::Recorded, rec.listed.price, (rec.listed.thinks, rec.listed.levels.clone())),
    };
    let persona = match case.world.persona.choice() {
        Ok(c) => c,
        Err(e) => return CaseResult::error(name, e),
    };
    let state = match State::new(case.world) {
        Ok(s) => s,
        Err(e) => return CaseResult::error(name, e),
    };
    let lang = state.world.lang.clone();
    let spoken = state.world.spoken;
    let workspace = state.workspace.clone();
    let drafts = state.world.drafts;
    let phone = EvalPhone::new(state);
    let core = IrisCore::new(Box::new(phone.clone()));
    core.set_workspace(workspace);
    if drafts {
        core.show_drafts(lang.clone());
    }
    match &host {
        Host::Replay(r) => core.set_http(Box::new(r.clone())),
        Host::Record(r, _) => core.set_http(Box::new(r.clone())),
    }
    core.set_brain(settings.brain.to_string_lossy().into_owned(), settings.library.to_string_lossy().into_owned());
    if !core.warm_up() {
        let why = core.brain_error().unwrap_or_default();
        return CaseResult::error(name, format!("the network could not be loaded from {}: {why} (ONNX Runtime 1.28 on LD_LIBRARY_PATH, CLAUDE.md)", settings.brain.display()));
    }
    let problem = || host.problem().or_else(|| phone.0.lock().unwrap().problems.first().cloned());
    let asked = json!({
        "mode": "only_ai", "model": {"provider": {"kind": "venice"}, "model": model, "thinks": thinks, "levels": levels},
        "thinking": if level.is_empty() { "off" } else { &level },
    });
    let every = Every { lang: &lang, spoken, persona: &persona, settings: &asked };
    let turns = match drive(&core, &phone, &case.turns, &every, &problem) {
        Ok(t) => t,
        Err(e) => return CaseResult::error(name, e),
    };
    let interactions = match &host {
        Host::Replay(r) if matches!(settings.mode, Mode::Rebuild) => match r.rebuilt().and_then(|c| c.save(&cassette, "").map(|()| c)) {
            Ok(c) => c.interactions,
            Err(e) => return CaseResult::error(name, e),
        },
        Host::Replay(r) => match r.finish() {
            Ok(()) => r.cassette().interactions.clone(),
            Err(e) => return CaseResult::error(name, e),
        },
        Host::Record(r, rec) => {
            let interactions = r.interactions();
            // a broken run (a refused key, an unknown model, a request that failed, a provider's error that the agent
            // can only call `protocol`) must not replace a good cassette
            let provider = || interactions.iter().enumerate().find_map(|(i, x)| x.provider_failure().map(|why| format!("round {}: {why}", i + 1)));
            if let Some(why) = turns.broken.clone().or_else(provider).or_else(|| interactions.is_empty().then(|| "the model was never asked".to_string())) {
                return CaseResult::error(name, format!("nothing recorded, the cassette stays as it was: {why}"));
            }
            let recorded = Cassette { source: Source::Recorded, note: String::new(), model: model.clone(), level: level.clone(), thinks, levels: levels.clone(), price, recorded: Some(jiff::Timestamp::now().to_string()), interactions: interactions.clone() };
            if let Err(e) = recorded.save(&cassette, &rec.key) {
                return CaseResult::error(name, e);
            }
            interactions
        }
    };
    let mut checked = check::evaluate(&case.expect, &phone.0.lock().unwrap(), &turns.answer, &turns.done);
    for (i, (turn, answer)) in case.turns.iter().zip(&turns.answers).enumerate() {
        let which = format!("the answer of turn {}", i + 1);
        checked.words(&which, answer, &turn.answer, &[]);
        checked.one_of(&which, answer, &turn.answer_one_of);
    }
    for (i, (turn, said)) in case.turns.iter().zip(&turns.interims).enumerate() {
        checked.interims(i + 1, said, turn.interims, &turn.interims_lack);
    }
    checked.rounds(case.expect.max_rounds, interactions.len());
    let met = checked.total - checked.failures.len();
    let mut failures = turns.failures;
    failures.extend(checked.failures);
    let status = match case.pending {
        Some(reason) => Status::Pending(reason),
        None if failures.is_empty() => Status::Passed,
        None => Status::Failed,
    };
    let tokens = interactions.iter().map(|i| i.usage()).collect::<Option<Vec<_>>>().filter(|u| !u.is_empty()).map(|u| u.iter().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)));
    let cost = tokens.zip(price).map(|(t, p)| p.cost(t));
    let first_text = if matches!(host, Host::Record(..)) { turns.first_text } else { Vec::new() };
    CaseResult { name: name.into(), status, checks: checked.total, met, failures, rounds: interactions.len(), tokens, cost, first_text, model, level, sent: interactions.into_iter().map(|i| i.level).collect(), source: Some(source) }
}

/// What the turns of a case came to.
struct Turns {
    /// The last turn's answer.
    answer: String,
    /// Each turn's answer ("" when it gave none).
    answers: Vec<String>,
    /// What Iris said before each turn's answer.
    interims: Vec<Vec<String>>,
    /// Every tool carried out, `{"id", "risk", "args", "result"}`.
    done: Vec<Value>,
    failures: Vec<String>,
    /// The first turn the technique broke off (a refused key, no credit, the network, an unknown model, the local brain
    /// instead of the model). A failure of the model itself is not one: it is a result.
    broken: Option<String>,
    first_text: Vec<Option<Duration>>,
}

/// Whether a turn's error code is the model's own failure (it kept calling tools, answered nothing usable, wrote too
/// much): a result the eval counts and records. Every other code is the technique failing (key, credit, network,
/// model id, provider), which measures nothing.
fn model_failure(code: &str) -> bool {
    use iris_agent::Error;
    matches!(Error::from_code(code), Some(Error::Steps | Error::Protocol | Error::Limit))
}

/// What is the same in every request of a case.
struct Every<'a> {
    lang: &'a str,
    spoken: bool,
    persona: &'a Value,
    settings: &'a Value,
}

/// Says each turn to the core as the app does, answers its confirmations as the case says, and keeps the history.
fn drive(core: &Arc<IrisCore>, phone: &EvalPhone, turns: &[case::Turn], every: &Every, problem: &dyn Fn() -> Option<String>) -> Result<Turns, String> {
    let mut out = Turns { answer: String::new(), answers: Vec::new(), interims: Vec::new(), done: Vec::new(), failures: Vec::new(), broken: None, first_text: Vec::new() };
    // each answer goes back with the `informed` the core gave it, as in the app
    let mut history: Vec<Value> = Vec::new();
    let parse = |text: String| serde_json::from_str::<Value>(&text).map_err(|e| format!("the core answered no JSON: {e}"));
    for (i, turn) in turns.iter().enumerate() {
        let n = i + 1;
        let memory = phone.0.lock().unwrap().memory();
        let name = format!("t{n}");
        if let Some(heard) = &turn.heard {
            match history.last_mut().filter(|said| said["role"] == "assistant") {
                Some(said) => said["heard"] = json!(heard),
                None => out.failures.push(format!("turn {n}: there is no answer that could have been interrupted")),
            }
        }
        let request = json!({
            "text": turn.say, "turn": name, "lang": every.lang, "online": true, "spoken": every.spoken,
            "settings": every.settings, "memory": memory, "history": history, "persona": every.persona,
        });
        phone.start_turn(Interruptions::new(Arc::downgrade(core), &name, turn));
        let mut r = parse(core.agent_turn(request.to_string()))?;
        let mut confirmed = false;
        let mut question = None;
        out.answer = String::new();
        loop {
            if let Some(p) = problem() {
                return Err(p);
            }
            match r["kind"].as_str() {
                Some("confirm") => {
                    let id = r["id"].as_str().unwrap_or_default().to_string();
                    match turn.confirm {
                        Some(Confirm::Direct(yes)) => {
                            confirmed = true;
                            r = parse(core.agent_confirm(id, yes, name.clone()))?;
                        }
                        Some(Confirm::Later(_)) => {
                            confirmed = true;
                            out.done.extend(r["done"].as_array().into_iter().flatten().cloned());
                            // the app writes its question into the history; here its data stand for the words
                            question = Some(format!("{} {}?", r["action"].as_str().unwrap_or_default(), r["args"]));
                            break;
                        }
                        None => {
                            out.failures.push(format!("turn {n}: unexpected confirmation of {} {}", r["action"], r["args"]));
                            core.agent_cancel(id);
                            break;
                        }
                    }
                }
                Some(kind @ ("answer" | "stopped")) => {
                    if (kind == "stopped") != turn.stop_after.is_some() {
                        out.failures.push(format!("turn {n}: {kind}, which the case does not expect"));
                    }
                    // after a stop there may be no words
                    out.answer = r["text"].as_str().unwrap_or_default().to_string();
                    out.done.extend(r["done"].as_array().into_iter().flatten().cloned());
                    break;
                }
                Some("failed") => {
                    let code = r["error"].as_str().unwrap_or("?");
                    let why = format!("turn {n} failed: {code}");
                    if !model_failure(code) {
                        out.broken.get_or_insert(why.clone());
                    }
                    out.failures.push(why);
                    out.done.extend(r["done"].as_array().into_iter().flatten().cloned());
                    break;
                }
                Some("local") => {
                    let why = format!("turn {n} went to the local brain ({})", r["reason"].as_str().unwrap_or("?"));
                    out.broken.get_or_insert(why.clone());
                    out.failures.push(why);
                    break;
                }
                _ => return Err(format!("turn {n}: the core answered {r}")),
            }
        }
        if turn.confirm.is_some() && !confirmed {
            out.failures.push(format!("turn {n}: a confirmation was expected, none came"));
        }
        if let Some(why) = phone.not_interrupted() {
            out.failures.push(format!("turn {n}: {why}"));
        }
        out.interims.push(phone.interims());
        out.first_text.push(phone.first_text());
        out.answers.push(out.answer.clone());
        history.push(json!({"role": "user", "content": turn.say}));
        history.extend(turn.interject.iter().map(|said| json!({"role": "user", "content": said.say})));
        let said = question.unwrap_or_else(|| out.answer.clone());
        if !said.is_empty() {
            history.push(json!({"role": "assistant", "content": said, "informed": r["informed"]}));
        }
    }
    Ok(out)
}
