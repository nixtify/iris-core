//! The command line of `iris eval`.

use super::{report, run, Mode, Recording, Settings};
use std::path::{Path, PathBuf};

const USAGE: &str = "usage: iris eval <name|all|path.toml>... [--replay | --rebuild | --record --model <id>] [--level <level>] [--brain <dir>]
  --replay   play the cassettes back (the default; no network)
  --rebuild  play hand-built cassettes back in order and write their requests as they are now (after a change to the
             system instruction or to what a tool returns); no network, recorded cassettes are refused
  --record   ask Venice for real and write the cassettes: costs money, agree on scope and cost first (evals/README.md).
             Needs VENICE_API_KEY and a build with --features record.
  --level    reasoning level: off, or a Venice effort level (none, minimal, low, medium, high, xhigh, max)
  --brain    the local network's directory (default: IRIS_BRAIN_DIR or models/brain)";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The case files a target names: `all` (every case in `evals/`), a path to a `.toml` file, or a case name.
fn cases(target: &str, dir: &Path) -> Result<Vec<PathBuf>, String> {
    if target == "all" {
        let mut all: Vec<PathBuf> = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect();
        all.sort();
        return Ok(all);
    }
    if target.ends_with(".toml") {
        return Ok(vec![PathBuf::from(target)]);
    }
    let path = dir.join(format!("{target}.toml"));
    if path.exists() {
        Ok(vec![path])
    } else {
        Err(format!("no case {target:?} in {}", dir.display()))
    }
}

/// Takes the value after `flag` out of `args`.
fn value(args: &mut Vec<String>, flag: &str) -> Result<Option<String>, String> {
    let Some(i) = args.iter().position(|a| a == flag) else { return Ok(None) };
    if i + 1 >= args.len() {
        return Err(format!("{flag} needs a value"));
    }
    let v = args.remove(i + 1);
    args.remove(i);
    Ok(Some(v))
}

fn take(args: &mut Vec<String>, flag: &str) -> bool {
    let before = args.len();
    args.retain(|a| a != flag);
    args.len() < before
}

#[cfg(feature = "record")]
fn upstream() -> Result<std::sync::Arc<dyn super::cassette::Upstream>, String> {
    Ok(std::sync::Arc::new(super::venice::Venice::new()))
}

#[cfg(not(feature = "record"))]
fn upstream() -> Result<std::sync::Arc<dyn super::cassette::Upstream>, String> {
    Err("this build cannot record: run `cargo run -p iris-cli --features record -- eval --record ...`".into())
}

fn settings(args: &mut Vec<String>) -> Result<Settings, String> {
    let level = value(args, "--level")?;
    if let Some(l) = &level {
        if !(l == "off" || iris_cloud::plain::EFFORTS.contains(&l.as_str())) {
            return Err(format!("unknown level {l:?}"));
        }
    }
    let model = value(args, "--model")?;
    let brain = value(args, "--brain")?.or_else(|| std::env::var("IRIS_BRAIN_DIR").ok()).map_or_else(|| root().join("models/brain"), PathBuf::from);
    let record = take(args, "--record");
    let rebuild = take(args, "--rebuild");
    take(args, "--replay");
    if record && rebuild {
        return Err("--record and --rebuild do not go together".into());
    }
    let mode = if record {
        let model = model.ok_or("--record needs --model <id> (a Venice model id)")?;
        let key = std::env::var("VENICE_API_KEY").ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).ok_or("--record needs VENICE_API_KEY in the environment")?;
        let upstream = upstream()?;
        let price = match super::price::fetch(upstream.as_ref(), &key, &model) {
            Ok(Some(p)) => Some(p),
            Ok(None) => {
                eprintln!("the catalog names no price for {model}: no costs in the report");
                None
            }
            Err(e) => {
                eprintln!("the price could not be read ({e}): no costs in the report");
                None
            }
        };
        Mode::Record(Recording { upstream, key, model, price })
    } else if model.is_some() {
        return Err("--model only goes with --record: playing back, the model is the cassette's".into());
    } else if rebuild {
        Mode::Rebuild
    } else {
        Mode::Replay
    };
    Ok(Settings { mode, level, brain, library: iris_brain::default_library() })
}

/// `iris eval ...`; returns the exit code: 0 when no case failed or could not be measured, 1 otherwise, 2 for a wrong
/// command line.
pub fn main(args: &[String]) -> i32 {
    let mut args = args.to_vec();
    let settings = match settings(&mut args) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return 2;
        }
    };
    if let Some(flag) = args.iter().find(|a| a.starts_with("--")) {
        eprintln!("unknown option {flag}\n{USAGE}");
        return 2;
    }
    if args.is_empty() {
        eprintln!("{USAGE}");
        return 2;
    }
    let mut paths = Vec::new();
    for target in &args {
        match cases(target, &root().join("evals")) {
            Ok(p) => paths.extend(p),
            Err(e) => {
                eprintln!("{e}");
                return 2;
            }
        }
    }
    let recording = matches!(settings.mode, Mode::Record(_));
    if let Mode::Record(r) = &settings.mode {
        eprintln!("recording {} case(s) with {} on Venice: real requests that cost money", paths.len(), r.model);
    }
    let results: Vec<_> = paths.iter().map(|p| run(&p.file_stem().unwrap_or_default().to_string_lossy(), p, &settings)).collect();
    print!("{}", report::render(&results, recording));
    i32::from(report::failed(&results))
}
