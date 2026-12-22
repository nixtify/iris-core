use super::*;
use crate::notes::SortBy;
use crate::workspace::Slot;
use yaml_rust2::{Yaml, YamlLoader};

/// What an import will do: the head as a YAML reader understands it, and the text after it.
fn read(content: &str) -> (Yaml, &str) {
    let (head, body) = content.strip_prefix("---\n").unwrap().split_once("\n---\n").unwrap();
    (YamlLoader::load_from_str(head).unwrap().remove(0), body)
}

#[test]
fn folders_are_directories() {
    let f = fixture();
    let school = f.folder(None, "Schule");
    let maths = f.folder(Some(&school), "Mathe");
    f.folder(Some(&maths), "Leer");
    f.note(None, "Oben", "");
    f.note(Some(&school), "Stundenplan", "");
    f.note(Some(&maths), "Brüche", "");
    let expected = [
        ".iris.toml",
        "Notizen/Oben.md",
        "Notizen/Schule/.iris.toml",
        "Notizen/Schule/Mathe/.iris.toml",
        "Notizen/Schule/Mathe/Brüche.md",
        "Notizen/Schule/Mathe/Leer/.iris.toml",
        "Notizen/Schule/Stundenplan.md",
    ];
    assert_eq!(f.paths(), expected);
}

#[test]
fn a_directory_says_what_the_folder_was() {
    let f = fixture();
    f.folder(None, "Anderes");
    let id = f.change(|e| folder::create(e, None, "Was? \"Neu\"", Sort { by: SortBy::Created, desc: true }));
    f.change(|e| folder::rename(e, &id, "Was? \"Alt\""));
    let about = f.content("Notizen/Was_ _Alt_/.iris.toml");
    let expected = format!(
        r#"id = "{id}"
name = "Was? \"Alt\""
sort = "created"
sort_desc = true
position = 2048
created = 2027-01-15T08:00:02Z
modified = 2027-01-15T08:00:03Z
"#
    );
    assert_eq!(about, expected);
    let table: toml::Table = about.parse().unwrap();
    assert_eq!(table["name"].as_str(), Some("Was? \"Alt\""));
    assert!(table["created"].is_datetime());
}

#[test]
fn a_note_begins_with_what_is_known_about_it() {
    let f = fixture();
    let id = f.note(None, "Rezept: Brot", "# Brot\n\n- [ ] Mehl\n");
    f.now.fetch_add(234, Ordering::Relaxed);
    f.change(|e| {
        note::set_pinned(e, &id, true)?;
        tags::add(e, tags::Owner::Note, &id, "Küche")?;
        tags::add(e, tags::Owner::Note, &id, "backen")
    });
    let expected = format!(
        r#"---
kind: "note"
id: "{id}"
title: "Rezept: Brot"
tags: ["backen", "Küche"]
pinned: true
position: 1024
created: 2027-01-15T08:00:01Z
modified: 2027-01-15T08:00:02.234Z
---
# Brot

- [ ] Mehl
"#
    );
    assert_eq!(f.content("Notizen/Rezept_ Brot.md"), expected);
}

/// Titles that mean something in YAML, and texts that look like the head or end their lines in another way.
#[test]
fn a_yaml_reader_finds_every_field_and_the_text_again() {
    let titles = [
        "Plan", "yes", "null", "~", "12", "1e3", "2027-01-15", "- a", "# a", "a: b", "a #b", "{a}", "[a, b]", "&a", "*a", "!a", "|", ">", "%a", "@a", "`a`", "'a'", "\"a\"", "a\\nb", "\\",
        "---", "...", "🍎 Äpfel", "a\u{a0}b", "a\u{200b}b", "\u{feff}a", "<<", "=",
    ];
    let bodies = ["", "\n", "Text", "---\nkind: note\n---\nText", "---", "\n---\n", "a\r\nb\r\n", "\u{feff}a", "a\rb\u{85}c\u{2028}d\0e", "  a\n\n\n", "```\n---\n", "äöü 🍎"];
    let f = fixture();
    for (n, title) in titles.iter().enumerate() {
        let body = bodies[n % bodies.len()];
        let folder = f.folder(None, &format!("Ordner {n}"));
        let id = f.note(Some(&folder), title, body);
        let tag = format!("{n} {}", titles[titles.len() - 1 - n]);
        f.change(|e| {
            note::set_pinned(e, &id, n % 2 == 0)?;
            tags::add(e, tags::Owner::Note, &id, &tag)?;
            tags::add(e, tags::Owner::Note, &id, "Alle")
        });
        let files = f.files();
        let file = files.iter().find(|file| file.path.starts_with(&format!("Notizen/Ordner {n}/")) && file.path.ends_with(".md")).unwrap();
        let (head, text) = read(&file.content);
        assert_eq!(text, body, "{title:?}");
        let row = f.ws.read(|r| r.need(Table::Note, &id)).unwrap();
        assert_eq!(head["kind"].as_str(), Some("note"));
        assert_eq!(head["id"].as_str(), Some(id.as_str()));
        assert_eq!(head["title"].as_str(), Some(*title));
        assert_eq!(head["pinned"].as_bool(), Some(n % 2 == 0));
        assert_eq!(head["position"].as_i64(), row["position"].as_i64());
        for (field, column) in [("created", "created_at"), ("modified", "modified_at")] {
            let moment: jiff::Timestamp = head[field].as_str().unwrap().parse().unwrap();
            assert_eq!(Some(moment.as_millisecond()), row[column].as_i64());
        }
        let mut tags: Vec<&str> = head["tags"].as_vec().unwrap().iter().map(|tag| tag.as_str().unwrap()).collect();
        tags.sort();
        assert_eq!(tags, [tag.as_str(), "Alle"]);
        assert_eq!(head.as_hash().unwrap().len(), 8, "a field without a check");
    }
}

/// The functions for notes refuse such a title, the table does not.
#[test]
fn what_got_into_the_table_past_the_rules_comes_out() {
    let f = fixture();
    // not in front: SQLite counts the characters up to the first NUL
    let title: String = ('\u{1}'..'\u{a0}').chain(['\0']).chain(['\u{2028}', '\u{2029}', '\u{feff}', '\u{fffe}', '\u{ffff}', '\u{202e}']).collect();
    for (id, created_at) in [("a\"b", i64::MAX), ("c", -99_999_999_999_999), ("d", 0)] {
        f.raw(Table::Note, json!({"id": id, "title": title, "created_at": created_at}));
        f.raw(Table::Folder, json!({"name": format!("{id}{}", title.replace('/', "").chars().take(70).collect::<String>()), "created_at": created_at}));
    }
    let mut created = Vec::new();
    for File { path, content } in f.files() {
        if path.ends_with(".md") {
            let (head, _) = read(&content);
            assert_eq!(head["title"].as_str(), Some(title.as_str()));
            created.push(head["created"].as_i64().map_or_else(|| head["created"].as_str().unwrap().to_string(), |ms| ms.to_string()));
        } else {
            let table: toml::Table = content.parse().unwrap();
            assert!(path == ".iris.toml" || table["name"].as_str().unwrap().contains('\u{1}'));
        }
        assert!(!path.contains(char::is_control));
        assert!(!content.contains(|c: char| c != '\n' && c.is_control() || matches!(c, '\u{feff}' | '\u{2028}' | '\u{2029}')), "written as it is");
    }
    created.sort();
    assert_eq!(created, ["-99999999999999", "1970-01-01T00:00:00Z", "9223372036854775807"]);
}

#[test]
fn a_folder_and_a_note_never_share_a_path() {
    let f = fixture();
    // the note is older, and still the folder keeps the name
    f.note(None, "Plan", "die Notiz");
    let plan = f.folder(None, "Plan.md");
    f.note(Some(&plan), "Innen", "");
    f.folder(None, "Plan");
    assert_eq!(f.paths()[1..], ["Notizen/Plan (2).md", "Notizen/Plan.md/.iris.toml", "Notizen/Plan.md/Innen.md", "Notizen/Plan/.iris.toml"]);
    assert!(f.content("Notizen/Plan (2).md").ends_with("die Notiz"));
}

#[test]
fn the_oldest_note_keeps_the_name() {
    let f = fixture();
    let first = f.note(None, "plan", "1");
    f.note(None, "Plan", "2");
    f.note(None, "Plan (2)", "3");
    // neither the order nor a later change counts
    f.change(|e| {
        note::reorder(e, &first, Slot::Last)?;
        note::append(e, &first, "!")
    });
    let texts: Vec<(String, String)> = f.files()[1..].iter().map(|file| (file.path.clone(), read(&file.content).1.to_string())).collect();
    assert_eq!(texts, [("Notizen/Plan (2).md", "3"), ("Notizen/Plan (3).md", "2"), ("Notizen/plan.md", "1\n!")].map(|(a, b)| (a.to_string(), b.to_string())));
}

#[test]
fn folders_may_be_nested_to_any_depth() {
    let f = fixture();
    f.change(|e| {
        let mut at: Option<String> = None;
        for _ in 0..1_500 {
            at = Some(folder::create(e, at.as_deref(), "a", Sort::default())?);
        }
        note::create(e, at.as_deref(), "unten", "")
    });
    let files = f.files();
    assert_eq!(files.len(), 1_502);
    assert!(files.iter().any(|file| file.path == format!("Notizen/{}unten.md", "a/".repeat(1_500))));
}
