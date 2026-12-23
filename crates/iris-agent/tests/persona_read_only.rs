//! The persona's core is fixed (docs/adr/0008, decision 17): only the user writes it. No tool of the registry and no
//! module reaches the persona files, and the one place that names them, the loader with its build script, only reads.

use iris_core::actions::registry;
use iris_core::modules;
use regex::Regex;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// The lines of a Rust file that are code, not comments.
fn code(text: &str) -> String {
    text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

#[test]
fn no_tool_and_no_module_points_at_the_persona() {
    for a in registry().all() {
        assert!(a.exec == "host" || a.exec == "core" || a.skill().is_some(), "{}: unknown executor {}", a.id, a.exec);
        assert!(!a.id.contains("persona") && !a.exec.contains("persona"), "{} reaches the persona", a.id);
    }
    for m in modules::all() {
        assert!(!m.id.contains("persona"), "module {} is about the persona", m.id);
    }
    // nor does an action or an argument set one of its dials
    for dial in iris_agent::persona::all().iter().flat_map(|p| p.dials()) {
        for a in registry().all() {
            assert!(!a.id.contains(dial.id()) && a.args.iter().all(|arg| arg.name != dial.id()), "{} sets the dial {}", a.id, dial.id());
        }
    }
    // a module's data (its tools, words, guidance) gives the model no path to the persona either
    let mut data = Vec::new();
    files(&root().join("modules"), &mut data);
    for path in data {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(!text.to_lowercase().contains("persona"), "{} names the persona", path.display());
    }
}

#[test]
fn only_the_loader_names_the_persona_files_and_it_only_reads() {
    let root = root();
    let loader = root.join("crates/iris-agent/src/persona.rs");
    let build = root.join("crates/iris-agent/build.rs");
    let reference = Regex::new(r"(\.\./)+personas\b|persona\.(toml|md|[a-z]{2,3}\.md)\b").unwrap();
    let mut sources = Vec::new();
    for entry in std::fs::read_dir(root.join("crates")).unwrap() {
        let krate = entry.unwrap().path();
        files(&krate.join("src"), &mut sources);
        sources.push(krate.join("build.rs"));
    }
    let mut checked = 0;
    for path in sources.iter().filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "rs")) {
        let name = path.file_name().unwrap().to_string_lossy();
        if *path == loader || *path == build || name.ends_with("_tests.rs") {
            continue;
        }
        let text = code(&std::fs::read_to_string(path).unwrap());
        assert!(!reference.is_match(&text), "{} names the persona files; only the loader may", path.display());
        checked += 1;
    }
    assert!(checked > 50, "the scan found only {checked} source files");

    let parts = root.join("crates/iris-agent/src/persona");
    for file in [loader, parts.join("dial.rs"), parts.join("character.rs")] {
        let text = code(&std::fs::read_to_string(&file).unwrap());
        for writes in ["std::fs", "fs::", "File::", "OpenOptions", "&mut self"] {
            assert!(!text.contains(writes), "{} uses {writes}: it must only read compiled-in packs", file.display());
        }
    }
    // the build script writes only the generated list into OUT_DIR, never a pack
    let build = code(&std::fs::read_to_string(build).unwrap());
    let writes: Vec<&str> = build.lines().filter(|l| l.contains("fs::write") || l.contains("File::") || l.contains("OpenOptions")).collect();
    assert_eq!(writes.len(), 1, "{writes:?}");
    assert!(writes[0].contains("OUT_DIR"), "{}", writes[0]);
}

#[test]
fn the_packs_are_handed_out_read_only() {
    // `&'static` values without setters: a caller can read a pack, never change it
    let packs: &'static [iris_agent::persona::Persona] = iris_agent::persona::all();
    assert!(packs.iter().any(|p| p.id() == iris_agent::persona::config().standard));
}
