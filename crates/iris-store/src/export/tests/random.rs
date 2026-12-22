//! Many notes whose titles are made to clash.

use super::*;
use crate::text::fold_name;
use std::collections::BTreeSet;

/// A small generator with a fixed seed, so that a failure can be repeated.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }

    /// A title of a few parts that become the same, or nearly, on the way to a file name.
    fn title(&mut self) -> String {
        let parts = [
            "Plan", "plan", "PLAN", "ß", "ss", "SS", "é", "e\u{301}", "ı", "İ", "I",
            " ", "  ", ".", "..", "/", "\\", ":", "?", " (2)", " (3)", ".md", "CON", "nul", "🍎", "\u{200b}", "\n", "\u{202e}",
        ];
        let mut title: String = (0..=self.roll(3)).map(|_| parts[self.roll(parts.len())]).collect();
        if self.roll(10) == 0 {
            title = title.repeat(40).chars().take(150).collect();
        }
        title
    }
}

#[test]
fn two_thousand_notes_have_paths_of_their_own() {
    let f = fixture();
    let mut dice = Dice(7);
    f.change(|e| {
        let mut folders = vec![Value::Null];
        let mut known = BTreeSet::new();
        for n in 0..100 {
            let parent = folders[dice.roll(folders.len())].clone();
            let name: String = dice.title().replace('/', "").chars().take(76).collect();
            // names are unique among siblings before they are cleaned, not after
            if known.insert((parent.to_string(), fold_name(&name))) && !name.is_empty() {
                let row = json!({"id": format!("f{n}"), "parent_id": parent, "name": name});
                folders.push(e.insert(Table::Folder, Row::from_iter(row.as_object().unwrap().clone()))?.into());
            }
        }
        assert!(folders.len() > 60, "{}", folders.len());
        for n in 0..2_000 {
            // half of them in one place, so that many clash
            let folder = if n % 2 == 0 { Value::Null } else { folders[dice.roll(folders.len())].clone() };
            let row = json!({"id": format!("n{n:04}"), "folder_id": folder, "title": dice.title(), "body": format!("Text {n}")});
            e.insert(Table::Note, Row::from_iter(row.as_object().unwrap().clone()))?;
        }
        Ok(())
    });
    let files = f.files();
    let notes: Vec<&File> = files.iter().filter(|file| file.content.starts_with("---\n")).collect();
    assert_eq!(notes.len(), 2_000);
    let texts: BTreeSet<&str> = notes.iter().map(|file| file.content.rsplit_once("\n---\n").unwrap().1).collect();
    assert_eq!(texts.len(), 2_000);

    // directories count too: none is called like a file
    let mut all: BTreeSet<&str> = BTreeSet::new();
    for file in &files {
        all.insert(&file.path);
        all.extend(file.path.match_indices('/').map(|(at, _)| &file.path[..at]));
    }
    assert!(all.len() > files.len());
    for fold in [str::to_lowercase, str::to_uppercase] {
        assert_eq!(all.iter().map(|path| fold(path)).collect::<BTreeSet<_>>().len(), all.len());
    }
    for path in &all {
        assert!(!path.contains("..") && !path.contains(['\\', ':', '?', '\n', '\u{202e}']), "{path:?}");
        for name in path.split('/') {
            assert!(!name.is_empty() && name.len() <= 120, "{path:?}");
            assert!(name == ".iris.toml" || !name.starts_with('.'), "{path:?}");
            assert!(!name.ends_with(['.', ' ']), "{path:?}");
            assert!(!["con", "nul"].contains(&name.split('.').next().unwrap().trim_end().to_lowercase().as_str()), "{path:?}");
        }
    }
    assert_eq!(f.files(), files);
}

/// The same rows under the same ids, written in another order.
#[test]
fn the_files_follow_from_the_rows_alone() {
    let rows: Vec<Value> = (0..40).map(|n| json!({"id": format!("n{n:02}"), "title": (if n % 2 == 0 { "Plan" } else { "plan" }), "created_at": START, "modified_at": START})).collect();
    let files = |rows: &[Value]| {
        let f = fixture();
        rows.iter().for_each(|row| drop(f.raw(Table::Note, row.clone())));
        f.files().into_iter().map(|file| (file.path, file.content.lines().find(|line| line.starts_with("id")).map(str::to_string))).collect::<Vec<_>>()
    };
    let backwards: Vec<Value> = rows.iter().rev().cloned().collect();
    assert_eq!(files(&rows), files(&backwards));
}
