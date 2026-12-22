//! Notes and lists as Markdown files (`docs/adr/0009`, decision 7). This only looks and returns paths with their
//! contents; writing them somewhere is up to the host. The format and the rules for file names are in
//! `export/README.md`.

mod fields;
mod lists;
mod markdown;
mod names;
mod notes;

use crate::refusal::Result;
use crate::tags;
use crate::workspace::Reader;
use fields::Fields;
use jiff::tz::TimeZone;

/// The hidden file that says what a directory stands for. No note, folder or list gets a name with a dot in front, so
/// nothing else can be called that.
const ABOUT: &str = ".iris.toml";

/// Counts up when an import has to read a file differently.
const VERSION: i64 = 1;

/// What the export takes from the language data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Words<'a> {
    /// The directory of the notes.
    pub notes: &'a str,
    /// The directory of the lists.
    pub lists: &'a str,
    /// The name of a file whose title leaves nothing to name it by.
    pub untitled: &'a str,
    /// What stands between 1 and 5 in one and a half.
    pub decimal: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Below the directory the person picks, with `/` between its parts. Never leads out of it.
    pub path: String,
    pub content: String,
}

/// The whole workspace as files, ordered by path. The same state gives the same files. `zone` is where the person is: a
/// list that is sorted by due date depends on it.
pub fn export(r: &Reader, words: &Words, zone: &TimeZone) -> Result<Vec<File>> {
    let roots = names::assign([(words.notes, ""), (words.lists, "")], words.untitled);
    let mut files = vec![File { path: ABOUT.into(), content: about(r, &roots)? }];
    files.extend(notes::files(r, &roots[0], words)?);
    files.extend(lists::files(r, &roots[1], words, zone)?);
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// The file at the root: which directory is which, whatever the language was, and what belongs to no single note.
fn about(r: &Reader, roots: &[String]) -> Result<String> {
    let mut about = Fields::default().number("version", VERSION).text("notes", &roots[0]).text("lists", &roots[1]).toml();
    for tag in tags::all(r)? {
        about += "\n[[tags]]\n";
        about += &Fields::default().text("name", &tag.name).text("color", &tag.color).toml();
    }
    Ok(about)
}

#[cfg(test)]
mod tests;
