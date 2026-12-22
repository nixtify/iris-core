//! What a request sends before the first answer, for a set of example sentences: the system instruction, every tool
//! of a phone (as before the selection) and the tools the selection sends (base, likely modules, `load_module`).
//! One JSON object per line; `scripts/count-tokens.py` counts them with real tokenizers.
//!
//! `cargo run -p iris-agent --example tool_tokens > requests.jsonl` (needs ONNX Runtime and `models/brain`).

use iris_brain::Brain;
use iris_core::actions::{registry, Action};
use iris_core::modules::Profile;
use iris_core::tool;
use iris_core::Classifier;
use iris_agent::{guidance, prompt, select};
use serde_json::{json, Value};
use std::path::Path;

/// Invented requests of different kinds: single commands, a follow-up topic, two topics at once, a knowledge question.
const SENTENCES: &[(&str, &str)] = &[
    ("de", "Stell einen Timer auf zehn Minuten"),
    ("de", "Wir brauchen noch Milch, Eier und Brot"),
    ("de", "Wie wird das Wetter morgen in Hamburg?"),
    ("de", "Wann habe ich morgen die erste Stunde?"),
    ("de", "Erinnere mich übermorgen um acht an den Zahnarzt"),
    ("de", "Spiel etwas Ruhiges und mach das Licht aus"),
    ("de", "Ruf Mama an"),
    ("de", "Merk dir, dass ich vegetarisch esse"),
    ("de", "Warum ist der Himmel blau?"),
    ("en", "Set an alarm for 6:30 tomorrow"),
    ("en", "What is on my calendar this week?"),
    ("en", "Add a note that the bike needs new brakes"),
];

fn functions(tools: &[tool::Tool]) -> Vec<Value> {
    tools.iter().map(tool::Tool::function).collect()
}

fn main() {
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/brain"));
    let brain = Brain::load(dir).expect("models/brain and ONNX Runtime on LD_LIBRARY_PATH");
    let phone: Vec<&Action> = registry().all().iter().filter(|a| a.profiles.contains(&Profile::Mobile)).collect();
    let now = prompt::clock(1_795_006_800_000, "Europe/Berlin").unwrap();
    for (lang, text) in SENTENCES {
        let ranking = brain.classify(text, lang);
        let likely = select::likely(&ranking, &[]);
        let offered = select::offered(&phone, &likely);
        let sent = tool::tools(&offered, lang);
        let mut selected = functions(&sent);
        selected.extend(select::load_tool(&select::loadable(&phone, &sent), lang).map(|t| t.function()));
        let line = json!({
            "lang": lang,
            "text": text,
            "likely": likely,
            "system": prompt::system(lang, &now, &guidance::offered(&offered, &likely).text, ""),
            "all": functions(&tool::tools(&phone, lang)),
            "selected": selected,
        });
        println!("{line}");
    }
}
