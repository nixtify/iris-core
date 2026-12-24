//! The example sentences of `specs/router.toml`, read with the shipped network (`models/brain`, or IRIS_BRAIN_DIR).

use iris_agent::provider::Provider;
use iris_agent::router::{self, Difficulty, Mode, Route, Settings, Signals};
use iris_agent::{ModelRef, Thinking};
use iris_core::Classifier;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
struct Spec {
    case: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    text: String,
    lang: String,
    difficulty: Difficulty,
    local: Vec<Mode>,
}

fn settings(mode: Mode) -> Settings {
    let model = ModelRef { provider: Provider::Venice, model: "m".into(), thinks: true, levels: vec!["low".into(), "high".into()] };
    Settings { mode, model: Some(model), thinking: Thinking::Auto }
}

#[test]
fn the_example_sentences_go_where_the_spec_says() {
    let dir = std::env::var("IRIS_BRAIN_DIR").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/brain")));
    if !dir.join("brain.onnx").exists() {
        eprintln!("no network in {}: router spec skipped", dir.display());
        return;
    }
    let brain = iris_brain::Brain::load(&dir).unwrap();
    let spec: Spec = toml::from_str(include_str!("../../../specs/router.toml")).unwrap();
    let mut failures = Vec::new();
    for case in &spec.case {
        let predictions = brain.classify(&case.text, &case.lang);
        let signals = Signals { text: &case.text, lang: &case.lang, top: predictions.first(), open_question: false, open_confirmation: false, repeat: false, online: true };
        let got = router::difficulty(&signals);
        if got != case.difficulty {
            failures.push(format!("{}: difficulty {got:?}, expected {:?} (network: {:?})", case.text, case.difficulty, predictions.first()));
        }
        for mode in [Mode::Local, Mode::Balanced, Mode::AiFirst, Mode::MostlyAi, Mode::OnlyAi] {
            let route = router::route(&settings(mode), &signals).route;
            let local = matches!(route, Route::Local { .. });
            let expected = mode == Mode::Local || case.local.contains(&mode);
            if local != expected {
                failures.push(format!("{}: in {mode:?} local={local}, expected {expected}", case.text));
            }
            // only a hard request makes the model think
            let level = if case.difficulty == Difficulty::Hard { "low" } else { "off" };
            if let Route::Agent { level: got, .. } = route {
                if got.name.as_deref() != Some(level) {
                    failures.push(format!("{}: in {mode:?} level={:?}, expected {level}", case.text, got.name));
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
