//! Short readings of the network's ranking to tap when it is unsure: never generic presets, only functions
//! it actually considered, with the values the user really said.

use crate::fallback::Prediction;
use crate::words::code;
use iris_core::labels;
use jiff::civil::Date;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub display: String,
    pub label: String,
    /// Only values the user actually supplied.
    pub text: String,
    pub heads: BTreeMap<String, String>,
    pub day: Date,
}

pub const MAX: usize = 3;
pub const MIN_SHARE: f32 = 0.12;

fn ranked(top: &[Prediction]) -> Vec<&Prediction> {
    let mut v: Vec<&Prediction> = top.iter().filter(|p| p.p.is_finite() && (0.0..=1.0).contains(&p.p)).collect();
    v.sort_by(|a, b| b.p.partial_cmp(&a.p).unwrap());
    let mut seen: Vec<&str> = Vec::new();
    v.retain(|p| {
        if seen.contains(&p.label.as_str()) {
            false
        } else {
            seen.push(&p.label);
            true
        }
    });
    v
}

/// A tail of unrelated low scores must not become a random recommendation.
pub fn offers(top: &[Prediction], text: &str, de: bool, heads: &BTreeMap<String, String>, today: Date) -> Vec<Offer> {
    let ranked = ranked(top);
    let eligible: Vec<&Prediction> = ranked.iter().copied().filter(|p| title(&p.label, de).is_some()).collect();
    let Some(best) = eligible.first().map(|p| p.p) else { return Vec::new() };
    if best < MIN_SHARE {
        return Vec::new();
    }
    if ranked.first().is_some_and(|p| p.label == "none" && p.p >= 0.75) {
        return Vec::new();
    }
    let strongest = family(&eligible[0].label);
    eligible
        .iter()
        .filter(|p| p.p >= MIN_SHARE.max(best * 0.45) && best - p.p <= 0.25 && (family(&p.label) == strongest || (p.p >= best * 0.7 && best - p.p <= 0.14)))
        .take(MAX)
        .map(|p| Offer { display: title(&p.label, de).unwrap().to_string(), label: p.label.clone(), text: text.to_string(), heads: heads.clone(), day: today })
        .collect()
}

/// A choice before running, when the two strongest functions are genuinely close.
pub fn ambiguous(top: &[Prediction]) -> bool {
    let mut p: Vec<&Prediction> = top.iter().filter(|p| title(&p.label, true).is_some() && p.p.is_finite()).collect();
    p.sort_by(|a, b| b.p.partial_cmp(&a.p).unwrap());
    p.len() > 1 && p[0].p < 0.85 && p[1].p >= 0.22 && p[0].p - p[1].p <= 0.18
}

/// Labels of one module group (`group` in module.toml, such as alarms, timers and the clock) may be offered side
/// by side; any other label stands alone.
fn family(label: &str) -> &str {
    labels::group(label).unwrap_or(label)
}

/// A short name of a function as a heading: "Raum", "Timer stellen". None: nothing to offer for it.
pub fn title(label: &str, de: bool) -> Option<&'static str> {
    labels::title(label, code(de))
}
