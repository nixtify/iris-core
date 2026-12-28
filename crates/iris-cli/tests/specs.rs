//! Every file in `core/specs` must pass. Files in `core/specs/pending` describe behaviour that is
//! wanted and not built yet: they are run and counted, and do not fail the build.

use iris_cli::run_spec;
use std::path::Path;

fn run_dir(dir: &Path) -> (usize, Vec<String>) {
    let (mut checks, mut problems) = (0, Vec::new());
    let mut files: Vec<_> = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "spec")).collect()).unwrap_or_default();
    files.sort();
    for path in files {
        let (n, failures) = run_spec(&std::fs::read_to_string(&path).unwrap());
        checks += n;
        problems.extend(failures.into_iter().map(|f| format!("{}:{} [{}] {}", path.file_name().unwrap().to_string_lossy(), f.line, f.case, f.message)));
    }
    (checks, problems)
}

#[test]
fn specs_pass() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs");
    let (checks, problems) = run_dir(&dir);
    assert!(checks > 0, "no specs found in {dir:?}");
    assert!(problems.is_empty(), "{} of {checks} checks failed:\n{}", problems.len(), problems.join("\n"));
}

/// The skills' words are shared by all sessions of a process. Nothing a case says may stay behind in them for another one.
#[test]
fn the_cases_pass_in_the_opposite_order_too() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs");
    let mut problems = Vec::new();
    for path in std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "spec")) {
        let source = std::fs::read_to_string(&path).unwrap();
        let cases: Vec<&str> = source.split("\n## ").collect();
        // what stands before the first case belongs to no case
        let turned: Vec<&str> = cases[..1].iter().chain(cases[1..].iter().rev()).copied().collect();
        let (checks, failures) = run_spec(&turned.join("\n## "));
        assert_eq!(checks, run_spec(&source).0, "{path:?}");
        problems.extend(failures.into_iter().map(|f| format!("{path:?} [{}] {}", f.case, f.message)));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn pending_specs_are_reported() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/pending");
    let (checks, problems) = run_dir(&dir);
    println!("pending specs: {} of {checks} checks do not pass yet", problems.len());
    for p in &problems {
        println!("  {p}");
    }
}
