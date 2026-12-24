//! The words this crate needs, from data: the language packs (`lang/<code>.toml`, `[nlu]` and `nlu.*` messages)
//! and the modules' labels (`modules/<id>`). No word of a language is written in Rust.

use crate::re::re;
use fancy_regex::Regex;
use iris_core::lang::LangPack;
use std::sync::{Arc, OnceLock};

fn packs() -> &'static [LangPack] {
    static PACKS: OnceLock<Vec<LangPack>> = OnceLock::new();
    PACKS.get_or_init(LangPack::builtin)
}

/// The language code for the crate's `de` flag (the app speaks German or English).
pub fn code(de: bool) -> &'static str {
    if de {
        "de"
    } else {
        "en"
    }
}

fn pack(lang: &str) -> &'static LangPack {
    packs().iter().find(|p| p.code == lang).or_else(|| packs().iter().find(|p| p.code == "en")).expect("English pack is built in")
}

/// A message of the language pack with its placeholders filled.
pub fn text(lang: &str, key: &str, args: &[(&str, &str)]) -> String {
    pack(lang).messages.get(key, args)
}

fn alternatives(f: impl Fn(&LangPack) -> &Vec<String>) -> String {
    let mut all: Vec<&str> = Vec::new();
    for p in packs() {
        for w in f(p) {
            if !all.contains(&w.as_str()) {
                all.push(w);
            }
        }
    }
    all.join("|")
}

/// A sentence that starts with a question word of any language.
pub fn question() -> Arc<Regex> {
    static RX: OnceLock<String> = OnceLock::new();
    re(RX.get_or_init(|| format!(r"(?iu)^(?:{})\b", alternatives(|p| &p.nlu.question))))
}

/// A sentence about the battery that asks for its time, not only how full it is.
pub fn battery_time() -> Arc<Regex> {
    static RX: OnceLock<String> = OnceLock::new();
    re(RX.get_or_init(|| format!(r"(?iu)\b(?:{})\b", alternatives(|p| &p.nlu.battery_time))))
}

/// A sentence that asks for knowledge without a question mark ("erzähl mir ...", "explain ...").
pub fn explain() -> Arc<Regex> {
    static RX: OnceLock<String> = OnceLock::new();
    re(RX.get_or_init(|| {
        let polite = alternatives(|p| &p.nlu.polite);
        let lead = if polite.is_empty() { String::new() } else { format!(r"(?:(?:{polite})\s+)?") };
        format!(r"(?iu)^{lead}(?:{})\b", alternatives(|p| &p.nlu.explain))
    }))
}
