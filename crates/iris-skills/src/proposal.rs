//! What a finished draft comes to, in few words: for the question to the user, said aloud as well as shown, and for the
//! model, which never gets the whole of it. All of it is counted in the draft, nothing is taken from what the model says.

use iris_core::LangPack;
use iris_store::steps::kind;
use iris_store::workspace::{self, Counts, Diff, Kind, Named, OpenDraft, Table};
use serde_json::{json, Map, Value};

/// How many titles of what is deleted are said. The rest is counted.
const SAID: usize = 3;
/// How many of them the model reads, and how much of each.
const TOLD: usize = 10;
const TITLE_CHARS: usize = 80;
/// The tables, in the order they are spoken of.
const TABLES: [Table; 7] = [Table::Folder, Table::Note, Table::List, Table::Section, Table::Task, Table::Tag, Table::Place];

/// A draft as the user is asked about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    /// "2 neue Ordner, 5 Notizen verschoben, 1 Notiz gelöscht: Alte Liste".
    pub spoken: String,
    /// What a yes has to say when something is deleted by it: "Ja, 1 Notiz löschen". `None`: nothing is, and any clear yes
    /// counts.
    pub yes: Option<String>,
    /// The same as `spoken` as facts for the model: `counts` for each kind of thing, and `deleted`, `loses_text`, `merged`
    /// with titles.
    pub facts: Map<String, Value>,
}

/// `None` when the draft leaves everything as it was: then there is nothing to ask.
pub fn proposal(draft: &OpenDraft, lang: &LangPack) -> workspace::Result<Option<Proposal>> {
    let diff = draft.diff()?;
    if diff.rows.is_empty() {
        return Ok(None);
    }
    let row = |named: &Named| diff.rows.iter().position(|row| (row.table, &row.id) == (named.table, &named.id));
    let mut deletions = draft.deletions()?;
    // in the order of the tree, so that what is named first is the same each time
    deletions.sort_by_key(|named| row(named));
    let (losing, gone): (Vec<Named>, Vec<Named>) = deletions.into_iter().partition(|named| row(named).is_some_and(|at| diff.rows[at].loses));
    let words = Words(lang);
    Ok(Some(Proposal { spoken: words.said(&diff, &gone, &losing), yes: words.yes(&gone, &losing), facts: facts(&diff, &gone, &losing) }))
}

struct Words<'a>(&'a LangPack);

impl Words<'_> {
    fn get(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.0.messages.get(&format!("draft.{key}"), args)
    }

    /// `n` with the form of `key` that goes with it: "1 Notiz", "5 Notizen".
    fn count(&self, key: &str, n: usize) -> String {
        self.get(&format!("{key}.{}", if n == 1 { "one" } else { "other" }), &[("n", &n.to_string())])
    }

    fn some(&self, table: Table, n: usize) -> String {
        self.count(kind(table), n)
    }

    fn said(&self, diff: &Diff, gone: &[Named], losing: &[Named]) -> String {
        let mut parts = Vec::new();
        for table in TABLES {
            let Some(counts) = diff.counts.get(&table) else { continue };
            if counts.added > 0 {
                parts.push(self.count(&format!("new.{}", kind(table)), counts.added));
            }
            for (key, n) in [("moved", counts.moved), ("changed", counts.changed), ("merged", counts.merged)] {
                if n > 0 {
                    parts.push(self.get(key, &[("what", &self.some(table, n))]));
                }
            }
        }
        // last, because what is said last is remembered
        for (key, table, named) in groups("removed", gone).chain(groups("loses", losing)) {
            parts.push(self.get(key, &[("what", &self.some(table, named.len())), ("names", &self.names(&named))]));
        }
        parts.join(", ")
    }

    /// The first titles, and how many there are besides.
    fn names(&self, named: &[&Named]) -> String {
        let titles: Vec<String> = named.iter().take(SAID).map(|n| cut(&n.name)).collect();
        let (titles, more) = (titles.join(", "), named.len().saturating_sub(SAID));
        if more == 0 { titles } else { self.get("names_more", &[("names", &titles), ("n", &more.to_string())]) }
    }

    fn yes(&self, gone: &[Named], losing: &[Named]) -> Option<String> {
        let gone = groups("", gone).map(|(_, table, named)| self.some(table, named.len()));
        let losing = groups("", losing).map(|(_, table, named)| self.get("text_of", &[("what", &self.some(table, named.len()))]));
        let what: Vec<String> = gone.chain(losing).collect();
        (!what.is_empty()).then(|| self.get("yes", &[("what", &what.join(&self.get("and", &[])))]))
    }
}

/// `named` by table, each group with `key`.
fn groups<'a>(key: &'static str, named: &'a [Named]) -> impl Iterator<Item = (&'static str, Table, Vec<&'a Named>)> {
    TABLES.into_iter().map(move |table| (key, table, named.iter().filter(|n| n.table == table).collect::<Vec<_>>())).filter(|(_, _, of)| !of.is_empty())
}

fn facts(diff: &Diff, gone: &[Named], losing: &[Named]) -> Map<String, Value> {
    let mut counts = Map::new();
    for (table, n) in &diff.counts {
        let Counts { added, removed, merged, changed, moved, .. } = *n;
        let of: Map<String, Value> = [("added", added), ("removed", removed), ("merged", merged), ("changed", changed), ("moved", moved)].into_iter().filter(|(_, n)| *n > 0).map(|(name, n)| (name.to_string(), json!(n))).collect();
        if !of.is_empty() {
            counts.insert(kind(*table).to_string(), Value::Object(of));
        }
    }
    let mut facts = Map::from_iter([("counts".to_string(), Value::Object(counts))]);
    let merged: Vec<Value> = diff.rows.iter().filter_map(|row| match &row.kind {
        Kind::Merged { into } => Some(json!({"title": cut(&row.title), "into": cut(&into.name)})),
        _ => None,
    }).collect();
    let titles = |named: &[Named]| named.iter().map(|n| json!(cut(&n.name))).collect::<Vec<_>>();
    // each list has its own room, so that a long one does not hide the next
    for (name, all) in [("deleted", titles(gone)), ("loses_text", titles(losing)), ("merged", merged)] {
        if !all.is_empty() {
            facts.insert(name.to_string(), json!(all[..all.len().min(TOLD)]));
        }
    }
    facts
}

fn cut(title: &str) -> String {
    title.chars().take(TITLE_CHARS).collect()
}
