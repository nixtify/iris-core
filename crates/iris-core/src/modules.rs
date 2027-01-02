//! Features as modules. Each directory `modules/<id>/` is one feature: `module.toml` with its actions (the tools,
//! see [`crate::actions`]) and the platforms it runs on, `lang/<code>.toml` with what the model is told about each
//! tool and argument, `specs.toml` with example sentences, and optionally `SKILL.md` with guidance for the model.
//! `build.rs` compiles every such directory in; [`load_dir`] reads a directory the same way at run time (for tests and
//! tools). The format is described in modules/README.md.

use crate::actions::{is_described_argument, largest_object, unless_problem, Action, ArgSpec};
use crate::host::Capability;
use crate::lang::Pattern;
use crate::tool::{Risk, MAX_ARGUMENTS_BYTES};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

mod confirm;
mod steps;

pub use confirm::{confirm_words, ConfirmWords};
pub use steps::step_word;

/// The text of one module as compiled in.
pub struct ModuleSource {
    pub dir: &'static str,
    pub module: &'static str,
    pub lang: &'static [(&'static str, &'static str)],
    pub skill: Option<&'static str>,
}

include!(concat!(env!("OUT_DIR"), "/modules.rs"));

/// Where a module makes sense: on the phone, on a desktop computer, on a server without a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    Mobile,
    Desktop,
    Server,
}

/// What the model is told about a module's tools in one language.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    /// Action id: what the tool does.
    #[serde(default)]
    pub tools: HashMap<String, String>,
    /// `"<action id>.<argument>"`: what the argument means, where its name and kind do not say it.
    #[serde(default)]
    pub args: HashMap<String, String>,
    /// A label of the local network (`[labels]` of module.toml): how it is offered and named to the user.
    #[serde(default)]
    pub labels: HashMap<String, LabelWords>,
    /// Action id: how the user names it when saying yes to it.
    #[serde(default)]
    pub confirm: HashMap<String, ConfirmWords>,
    /// The module's id, or an action id where that says more: what Iris works on, in a word ([`step_word`]).
    #[serde(default)]
    pub steps: HashMap<String, String>,
}

/// The words for one label of the local network.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelWords {
    /// A short heading to tap when the network is unsure ("Timer stellen …"); without one the label is not offered.
    pub title: Option<String>,
    /// The label inside a sentence ("einen Timer stellen").
    pub name: Option<String>,
    /// For a label that `acts` and whose sentence has words of the user's own, a title or a fact, in which a "not" may
    /// stand: how a sentence asks for it not to be done ("Merk dir das nicht"). Any other "not" belongs to those words.
    pub refused: Option<Pattern>,
}

/// A label of the local network that belongs to this module.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Label {
    /// How the label is written in the network's context line (part of the network's input, as it was trained).
    pub context: Option<String>,
    /// It does something instead of telling something: with a "not" in the sentence the opposite is asked for.
    #[serde(default)]
    pub acts: bool,
}

/// A module's `SKILL.md` (the Agent Skills format): a name, what it is about, and the guidance itself, which the model
/// gets with the module's tools (`iris_agent::guidance`).
#[derive(Debug, Clone)]
pub struct SkillDoc {
    pub name: String,
    pub description: String,
    pub body: String,
}

#[derive(Debug)]
pub struct Module {
    pub id: String,
    /// Modules whose labels are close enough to offer side by side when the network is unsure (`clock`).
    pub group: Option<String>,
    /// Offered to the model in every request, whatever the request is about (memory, undo).
    pub base: bool,
    /// The results of its actions go to the model as they are, also when names are hidden (`iris_agent`, `veil.rs`).
    pub plain_results: bool,
    pub profiles: Vec<Profile>,
    /// The local network's labels for this feature.
    pub labels: HashMap<String, Label>,
    pub actions: Vec<Action>,
    /// By language code.
    pub words: HashMap<String, Words>,
    pub skill: Option<SkillDoc>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    module: Header,
    #[serde(default)]
    labels: HashMap<String, Label>,
    #[serde(default, rename = "action")]
    actions: Vec<Action>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    id: String,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    base: bool,
    #[serde(default)]
    plain_results: bool,
    profiles: Vec<Profile>,
}

/// One module from its texts. `dir` is the directory name, which must be the module's id; every action's id is
/// `<module id>.<verb>`, and every described tool or argument must exist.
pub fn parse(dir: &str, module: &str, lang: &[(&str, &str)], skill: Option<&str>) -> Result<Module, String> {
    let file: File = toml::from_str(module).map_err(|e| format!("modules/{dir}/module.toml: {}", e.message()))?;
    let id = file.module.id;
    if id != dir {
        return Err(format!("modules/{dir}/module.toml: id {id:?} is not the directory name"));
    }
    if file.module.profiles.is_empty() {
        return Err(format!("modules/{dir}/module.toml: no profile"));
    }
    let mut actions = file.actions;
    for a in &mut actions {
        if a.family() != id || !a.id.contains('.') {
            return Err(format!("modules/{dir}/module.toml: action {:?} is not {id}.<verb>", a.id));
        }
        if let Some(problem) = a.args.iter().find_map(ArgSpec::problem).or_else(|| unless_problem(&a.args)) {
            return Err(format!("modules/{dir}/module.toml: action {}: {problem}", a.id));
        }
        let largest = largest_object(&a.args);
        if largest > MAX_ARGUMENTS_BYTES {
            return Err(format!("modules/{dir}/module.toml: action {}: a call within its limits can take {largest} bytes, more than the {MAX_ARGUMENTS_BYTES} a call may have; lower count or max", a.id));
        }
        if a.preview && (a.skill().is_none() || !a.need.contains(&Capability::Workspace) || a.risk == Risk::Read) {
            return Err(format!("modules/{dir}/module.toml: action {}: preview is for changes of the workspace", a.id));
        }
        a.profiles = file.module.profiles.clone();
    }
    let mut words = HashMap::new();
    for (code, text) in lang {
        let w: Words = toml::from_str(text).map_err(|e| format!("modules/{dir}/lang/{code}.toml: {}", e.message()))?;
        for key in w.tools.keys() {
            if !actions.iter().any(|a| a.id == *key) {
                return Err(format!("modules/{dir}/lang/{code}.toml: {key} is described but no action of the module"));
            }
        }
        for key in w.args.keys() {
            if !is_described_argument(&actions, key) {
                return Err(format!("modules/{dir}/lang/{code}.toml: {key} is no argument of the module"));
            }
        }
        if let Some(key) = w.labels.keys().find(|k| !file.labels.contains_key(*k)) {
            return Err(format!("modules/{dir}/lang/{code}.toml: label {key} is not in [labels] of module.toml"));
        }
        for (key, confirm) in &w.confirm {
            let problem = actions.iter().find(|a| a.id == *key).map_or(Some("no action of the module".into()), |a| confirm.problem(a));
            if let Some(problem) = problem {
                return Err(format!("modules/{dir}/lang/{code}.toml: [confirm] {key}: {problem}"));
            }
        }
        if let Some(problem) = w.steps.iter().find_map(|(key, word)| steps::problem(&id, &actions, key, word)) {
            return Err(format!("modules/{dir}/lang/{code}.toml: [steps] {problem}"));
        }
        words.insert(code.to_string(), w);
    }
    let skill = skill.map(|s| skill_doc(s).ok_or_else(|| format!("modules/{dir}/SKILL.md: needs a front matter with name and description, and a text after it"))).transpose()?;
    if let Some(s) = &skill {
        if s.name != id {
            return Err(format!("modules/{dir}/SKILL.md: name {:?} is not the module id", s.name));
        }
    }
    if actions.is_empty() && file.labels.is_empty() {
        return Err(format!("modules/{dir}/module.toml: neither actions nor labels"));
    }
    Ok(Module { id, group: file.module.group, base: file.module.base, plain_results: file.module.plain_results, profiles: file.module.profiles, labels: file.labels, actions, words, skill })
}

/// `---\nname: x\ndescription: y\n---\nbody`. None of the three may be empty.
fn skill_doc(text: &str) -> Option<SkillDoc> {
    let rest = text.strip_prefix("---")?.trim_start_matches(['\r', '\n']);
    let (head, body) = rest.split_once("\n---")?;
    // the body starts on the next line; it may begin with a dash of its own (a list)
    let body = Some(body.split_once('\n')?.1.trim()).filter(|b| !b.is_empty())?;
    let field = |name: &str| head.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':').map(|v| v.trim().to_string())).filter(|v| !v.is_empty());
    Some(SkillDoc { name: field("name")?, description: field("description")?, body: body.to_string() })
}

/// The platforms this build was made for (the features `mobile`, `desktop`, `server`); empty when it was made for none
/// in particular and has every module. What is offered to one host is still [`crate::actions::Registry::available`].
pub fn built_for() -> &'static [Profile] {
    BUILT_FOR
}

/// This build has the modules of `profile` and of no other platform. An app can assert it at compile time, but only in
/// its product build, behind a feature of its own: a test build may have several platforms, and there this is false.
/// `#[cfg(feature = "product")] const _: () = assert!(iris_core::modules::built_only_for(Profile::Desktop));`
pub const fn built_only_for(profile: Profile) -> bool {
    BUILT_FOR.len() == 1 && BUILT_FOR[0] as u8 == profile as u8
}

/// The modules compiled into the engine.
pub fn all() -> &'static [Module] {
    static ALL: OnceLock<Vec<Module>> = OnceLock::new();
    ALL.get_or_init(|| SOURCES.iter().map(|s| parse(s.dir, s.module, s.lang, s.skill).unwrap_or_else(|e| panic!("{e}"))).collect())
}

pub fn get(id: &str) -> Option<&'static Module> {
    all().iter().find(|m| m.id == id)
}

/// Reads every module of a directory laid out like `modules/`, the way the build does.
pub fn load_dir(root: &Path) -> Result<Vec<Module>, String> {
    let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let mut dirs: Vec<_> = std::fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.join("module.toml").is_file()).collect();
    dirs.sort();
    dirs.iter()
        .map(|dir| {
            let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let mut lang = Vec::new();
            if let Ok(entries) = std::fs::read_dir(dir.join("lang")) {
                for p in entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "toml")) {
                    lang.push((p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), read(&p)?));
                }
            }
            lang.sort();
            let skill = dir.join("SKILL.md");
            let skill = if skill.is_file() { Some(read(&skill)?) } else { None };
            let lang: Vec<(&str, &str)> = lang.iter().map(|(c, t)| (c.as_str(), t.as_str())).collect();
            parse(&name, &read(&dir.join("module.toml"))?, &lang, skill.as_deref())
        })
        .collect()
}

#[cfg(test)]
mod tests;
