//! The packs the user imported (personas/README.md, "Importing"). Such a pack is a stranger's text that goes along with every
//! request, so it passes the check of the shipped ones and the limits of a file, and only the app brings one here: no
//! tool, no module and no upkeep (`tests/persona_read_only.rs`). The app keeps the files; the core holds what it was
//! given last, until the process ends.

use super::fault::{Fault, Place, Problem};
use super::{config, get as shipped, read, Config, Persona};
use serde::Deserialize;
use std::sync::{Arc, PoisonError, RwLock};

/// The bounds of an import (`[import]` in `personas/config.toml`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub max_bytes: usize,
    pub max_packs: usize,
    pub max_faults: usize,
}

static LOADED: RwLock<Vec<Arc<Persona>>> = RwLock::new(Vec::new());

/// Reads the one file of a pack and checks it; nothing is kept. Every mistake is named, as far as [`Limits::max_faults`].
pub fn check(source: &str) -> Result<Persona, Vec<Fault>> {
    let config = config();
    checked(source, config).map_err(|mut faults| {
        faults.truncate(config.import.max_faults);
        faults
    })
}

fn checked(source: &str, config: &Config) -> Result<Persona, Vec<Fault>> {
    let (bytes, max) = (source.len(), config.import.max_bytes);
    if bytes > max {
        return Err(vec![Place::default().is(Problem::TooBig { bytes, max })]);
    }
    // a file from Windows says the same
    let table = read::table(&source.replace("\r\n", "\n"))?;
    let pack = read::pack(table, config, |id| shipped(id).map(|_| Problem::Taken))?;
    Ok(Persona { imported: true, ..pack })
}

/// Takes `sources` as the imported packs, in place of the ones before. One that is not right leaves the others alone. The
/// answer has one entry per source, in their order: the id, or what is wrong.
pub fn load(sources: &[String]) -> Vec<Result<String, Vec<Fault>>> {
    let max = config().import.max_packs;
    let mut packs: Vec<Arc<Persona>> = Vec::new();
    let mut results = Vec::new();
    for source in sources {
        let result = check(source).and_then(|pack| {
            let problem = match () {
                _ if packs.iter().any(|p| p.id() == pack.id()) => Some(Place::default().field("id").is(Problem::Twice)),
                _ if packs.len() == max => Some(Place::default().is(Problem::TooMany { max })),
                _ => None,
            };
            problem.map_or(Ok(pack), |fault| Err(vec![fault]))
        });
        results.push(result.map(|pack| {
            let id = pack.id().to_string();
            packs.push(Arc::new(pack));
            id
        }));
    }
    *LOADED.write().unwrap_or_else(PoisonError::into_inner) = packs;
    results
}

/// The imported packs, in the order they were given.
pub fn all() -> Vec<Arc<Persona>> {
    LOADED.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The imported pack `id`.
pub fn get(id: &str) -> Option<Arc<Persona>> {
    all().into_iter().find(|p| p.id() == id)
}
