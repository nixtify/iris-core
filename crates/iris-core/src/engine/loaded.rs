//! The words of a skill, read and checked. Reading them compiles hundreds of patterns, which takes far longer than most
//! requests, and they are the same for every engine. So each source is read once in a process and shared. Nothing in here
//! changes afterwards: what a conversation leaves behind is in the [`super::Engine`].

use crate::lang::{LangPack, Messages};
use crate::skill::{Manifest, Pattern, SkillError, SkillLanguage};
use regex::Regex;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// A skill's words in one language.
pub(super) struct Loaded {
    pub patterns: Vec<Pattern>,
    pub messages: Messages,
    pub words: HashMap<String, Vec<String>>,
    pub expressions: HashMap<String, Regex>,
    pub rewrites: Vec<(Regex, String)>,
    pub tables: HashMap<String, HashMap<String, String>>,
}

/// By the text of the file, so another text is always read anew. What is wrong with a file is not kept.
static LOADED: LazyLock<Mutex<HashMap<&'static str, Arc<Loaded>>>> = LazyLock::new(Mutex::default);

static BUILTIN: LazyLock<Vec<Arc<LangPack>>> = LazyLock::new(|| LangPack::builtin().into_iter().map(Arc::new).collect());

/// The packs compiled into the engine, by code.
pub(super) fn builtin() -> HashMap<String, Arc<LangPack>> {
    BUILTIN.iter().map(|pack| (pack.code.clone(), pack.clone())).collect()
}

/// `source` is what the skill of `manifest` says for the language `code`.
pub(super) fn load(source: &'static str, manifest: &Manifest, code: &str) -> Result<Arc<Loaded>, SkillError> {
    let known = LOADED.lock().unwrap_or_else(PoisonError::into_inner).get(source).cloned();
    let loaded = match known {
        Some(loaded) => loaded,
        None => {
            let loaded = Arc::new(read(source, &manifest.id, code)?);
            // another thread may have read it meanwhile: all share the one that was kept first
            LOADED.lock().unwrap_or_else(PoisonError::into_inner).entry(source).or_insert(loaded).clone()
        }
    };
    match loaded.patterns.iter().find(|p| !manifest.intents.iter().any(|i| i.id == p.intent)) {
        Some(p) => Err(SkillError::UnknownIntent { skill: manifest.id.clone(), intent: p.intent.clone() }),
        None => Ok(loaded),
    }
}

fn read(source: &str, skill: &str, code: &str) -> Result<Loaded, SkillError> {
    let parsed: SkillLanguage = toml::from_str(source).map_err(|e| SkillError::Language { skill: skill.into(), code: code.into(), error: e.to_string() })?;
    let compile = |re: &str| Regex::new(re).map_err(|e| SkillError::Pattern { skill: skill.into(), code: code.into(), re: re.into(), error: e.to_string() });
    Ok(Loaded {
        patterns: parsed.patterns.into_iter().map(|p| Ok(Pattern { re: compile(&p.re)?, intent: p.intent })).collect::<Result<_, _>>()?,
        messages: parsed.messages,
        words: parsed.words,
        expressions: parsed.expressions.into_iter().map(|(name, re)| Ok((name, compile(&re)?))).collect::<Result<_, _>>()?,
        rewrites: parsed.rewrites.into_iter().map(|r| Ok((compile(&r.re)?, r.to))).collect::<Result<_, _>>()?,
        tables: parsed.tables,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: &str = "[[pattern]]\nintent = \"set\"\nre = \"^wecker$\"\n";

    fn manifest(intent: &str) -> Manifest {
        toml::from_str(&format!("id = \"alarm\"\n[[intent]]\nid = \"{intent}\"\n")).unwrap()
    }

    #[test]
    fn a_text_is_read_once_and_another_one_anew() {
        let first = load(WORDS, &manifest("set"), "de").unwrap();
        assert!(Arc::ptr_eq(&first, &load(WORDS, &manifest("set"), "de").unwrap()));
        let other = load("[[pattern]]\nintent = \"set\"\nre = \"^alarm$\"\n", &manifest("set"), "de").unwrap();
        assert!(other.patterns[0].re.is_match("alarm") && !first.patterns[0].re.is_match("alarm"));
    }

    #[test]
    fn a_known_text_is_still_checked_against_the_manifest() {
        load(WORDS, &manifest("set"), "de").unwrap();
        let refused = load(WORDS, &manifest("show"), "de").err();
        assert!(matches!(refused, Some(SkillError::UnknownIntent { intent, .. }) if intent == "set"));
    }

    #[test]
    fn a_broken_text_is_refused_each_time() {
        for _ in 0..2 {
            let refused = load("[[pattern]]\nintent = \"set\"\nre = \"(\"\n", &manifest("set"), "de").err();
            assert!(matches!(refused, Some(SkillError::Pattern { re, .. }) if re == "("));
        }
    }
}
