//! The report of an eval run: one block per case and a total. Only measured numbers are shown; what was not measured
//! says so ("unknown", "n/a"); a cost only appears when the tokens and the catalog's price are both known.

use super::cassette::Source;
use super::{CaseResult, Status};
use std::fmt::Write;

fn tokens(t: Option<(u64, u64)>) -> String {
    t.map_or_else(|| "tokens unknown".into(), |(i, o)| format!("tokens in {i} out {o}"))
}

fn cost(c: Option<f64>) -> String {
    c.map_or_else(String::new, |c| format!("  cost ${c:.4}"))
}

fn first_text(r: &CaseResult, recording: bool) -> String {
    if !recording {
        return "first text n/a".into();
    }
    let turns: Vec<String> = r.first_text.iter().map(|t| t.map_or_else(|| "none".into(), |d| format!("{} ms", d.as_millis()))).collect();
    format!("first text {}", turns.join(", "))
}

/// The report of `results`. `recording`: the answers came from a real model just now.
pub fn render(results: &[CaseResult], recording: bool) -> String {
    let mut out = String::new();
    let width = results.iter().map(|r| r.name.chars().count()).max().unwrap_or(0);
    for r in results {
        let status = match &r.status {
            Status::Passed => "passed",
            Status::Failed => "FAILED",
            Status::Pending(_) => "pending",
            Status::Error(_) => "ERROR",
        };
        let source = match r.source {
            Some(Source::HandBuilt) => ", hand-built cassette",
            Some(Source::Recorded) if !recording => ", recorded cassette",
            _ => "",
        };
        if let Status::Error(e) = &r.status {
            let _ = writeln!(out, "{:width$}  {status}  {e}", r.name);
            continue;
        }
        let level = if r.level.is_empty() { "default" } else { r.level.as_str() };
        let _ = writeln!(out, "{:width$}  {status}  {}/{} checks  {} rounds  {}{}  {}  (model {}, level {level}{source})", r.name, r.met, r.checks, r.rounds, tokens(r.tokens), cost(r.cost), first_text(r, recording), r.model);
        if let Status::Pending(reason) = &r.status {
            let _ = writeln!(out, "{:width$}    pending: {reason}", "");
        }
        for f in &r.failures {
            let _ = writeln!(out, "{:width$}    - {f}", "");
        }
    }
    let count = |f: &dyn Fn(&CaseResult) -> bool| results.iter().filter(|r| f(r)).count();
    let (passed, failed) = (count(&|r| r.status == Status::Passed), count(&|r| r.status == Status::Failed));
    let (pending, errors) = (count(&|r| matches!(r.status, Status::Pending(_))), count(&|r| matches!(r.status, Status::Error(_))));
    let measured: Vec<&CaseResult> = results.iter().filter(|r| !matches!(r.status, Status::Error(_))).collect();
    let rounds: usize = measured.iter().map(|r| r.rounds).sum();
    let all_tokens = measured.iter().map(|r| r.tokens).collect::<Option<Vec<_>>>().filter(|t| !t.is_empty()).map(|t| t.iter().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)));
    let all_cost = measured.iter().map(|r| r.cost).collect::<Option<Vec<_>>>().filter(|c| !c.is_empty()).map(|c| c.iter().sum());
    let _ = writeln!(out, "\n{passed} passed, {failed} failed, {pending} pending, {errors} errors; {rounds} rounds; {}{}", tokens(all_tokens), cost(all_cost));
    // only answers of a real model say anything about a model: hand-built cassettes are fixtures and stay apart
    let from = |source: Source, status: Status| count(&|r| r.source == Some(source) && r.status == status);
    let (hit, miss) = (from(Source::Recorded, Status::Passed), from(Source::Recorded, Status::Failed));
    let rate = if hit + miss == 0 { "n/a (no recorded cassette)".to_string() } else { format!("{hit}/{} ({}%)", hit + miss, hit * 100 / (hit + miss)) };
    let _ = writeln!(out, "hit rate of the model: {rate}");
    let (fixed, broken) = (from(Source::HandBuilt, Status::Passed), from(Source::HandBuilt, Status::Failed));
    if fixed + broken > 0 {
        let _ = writeln!(out, "hand-built cassettes (fixtures, no model asked): {fixed} passed, {broken} failed");
    }
    out
}

/// Whether the run went wrong: a failed case or one that could not be measured. Pending cases do not count.
pub fn failed(results: &[CaseResult]) -> bool {
    results.iter().any(|r| matches!(r.status, Status::Failed | Status::Error(_)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn result(name: &str, status: Status, failures: &[&str], tokens: Option<(u64, u64)>) -> CaseResult {
        CaseResult {
            name: name.into(),
            status,
            checks: 3,
            met: 3 - failures.len(),
            failures: failures.iter().map(|f| f.to_string()).collect(),
            rounds: 2,
            tokens,
            cost: tokens.map(|t| crate::eval::price::Price { input_usd: 0.5, output_usd: 2.0 }.cost(t)),
            first_text: vec![Some(Duration::from_millis(840))],
            model: "hand-built".into(),
            level: String::new(),
            source: Some(Source::HandBuilt),
        }
    }

    #[test]
    fn the_report_counts_pending_apart_and_invents_no_numbers() {
        let results = [
            result("termin", Status::Passed, &[], None),
            result("falsch", Status::Failed, &["event: 0 match"], None),
            result("einkauf", Status::Pending("Listen ohne Abschnitte".into()), &["entry: 0 match"], None),
            CaseResult::error("kaputt", "no cassette".into()),
        ];
        let text = render(&results, false);
        assert!(text.contains("termin   passed  3/3 checks  2 rounds  tokens unknown  first text n/a"), "{text}");
        assert!(text.contains("- event: 0 match") && text.contains("pending: Listen ohne Abschnitte"), "{text}");
        assert!(text.contains("kaputt   ERROR  no cassette"), "{text}");
        assert!(text.contains("1 passed, 1 failed, 1 pending, 1 errors; 6 rounds; tokens unknown"), "{text}");
        assert!(text.contains("hit rate of the model: n/a (no recorded cassette)"), "hand-built answers are no measurement: {text}");
        assert!(text.contains("hand-built cassettes (fixtures, no model asked): 1 passed, 1 failed"), "{text}");
        assert!(failed(&results));
        assert!(!failed(&results[..1]));
    }

    #[test]
    fn measured_tokens_and_times_are_shown_when_recording() {
        let recorded = |name: &str, status: Status, tokens: (u64, u64)| CaseResult { source: Some(Source::Recorded), ..result(name, status, &[], Some(tokens)) };
        let results = [recorded("a", Status::Passed, (1000, 50)), recorded("b", Status::Passed, (200, 10)), recorded("c", Status::Failed, (0, 0))];
        let text = render(&results, true);
        assert!(text.contains("tokens in 1000 out 50  cost $0.0006  first text 840 ms"), "{text}");
        assert!(text.contains("2 passed, 1 failed, 0 pending, 0 errors; 6 rounds; tokens in 1200 out 60  cost $0.0007"), "{text}");
        assert!(text.contains("hit rate of the model: 2/3 (66%)") && !text.contains("hand-built cassettes"), "{text}");
    }
}
