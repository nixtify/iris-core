//! The search index: parts of words, folding, and that it follows every write.

use super::*;

#[test]
fn finds_parts_of_words_without_case_and_diacritics() {
    let f = fixture();
    f.agent(|e| {
        e.insert(Table::Note, row(json!({"id": "a", "title": "Einkauf", "body": "Hafermilch und Käse"})))?;
        e.insert(Table::Note, row(json!({"id": "b", "title": "KÄSEKUCHEN"})))?;
        list(e, "Einkauf")?;
        e.insert(Table::Task, row(json!({"id": "t", "list_id": "Einkauf", "title": "Hafermilch", "remark": "im Angebot"})))?;
        e.insert(Table::Task, row(json!({"id": "u", "list_id": "Einkauf", "title": "Brot", "description": "vom Bäcker"})))
    });
    assert_eq!(search(&f, Table::Note, "milch"), ["a"]);
    assert_eq!(search(&f, Table::Note, "kase"), ["a", "b"]);
    assert_eq!(search(&f, Table::Note, "KÄSE"), ["a", "b"]);
    assert_eq!(search(&f, Table::Task, "MILCH"), ["t"]);
    assert_eq!(search(&f, Table::Task, "angebot"), ["t"]);
    assert_eq!(search(&f, Table::Task, "backer"), ["u"]);
}

#[test]
fn follows_changes_and_their_undo() {
    let f = fixture();
    let insert = json!({"id": "a", "title": "Einkauf", "body": "Hafermilch"});
    f.agent(|e| e.insert(Table::Note, row(insert)));
    let (changed, _) = f.agent(|e| set(e, Table::Note, "a", json!({"body": "Brot"})));
    assert!(search(&f, Table::Note, "milch").is_empty());
    assert_eq!(search(&f, Table::Note, "brot"), ["a"]);
    f.undo(&changed).unwrap();
    assert_eq!(search(&f, Table::Note, "milch"), ["a"]);
    assert!(search(&f, Table::Note, "brot").is_empty());

    let (deleted, _) = f.agent(|e| e.delete(Table::Note, "a"));
    assert!(search(&f, Table::Note, "milch").is_empty());
    f.undo(&deleted).unwrap();
    assert_eq!(search(&f, Table::Note, "milch"), ["a"]);
    assert_sound(&f.raw());
}

/// The index refers to rows by number; those must survive a VACUUM after deletions.
#[test]
fn survives_a_vacuum() {
    let f = fixture();
    f.agent(|e| {
        for n in 0..5 {
            e.insert(Table::Note, row(json!({"id": format!("{n}"), "title": format!("Notiz Nummer {n}")})))?;
        }
        e.delete(Table::Note, "1")
    });
    f.raw().execute_batch("VACUUM").unwrap();
    assert_eq!(search(&f, Table::Note, "nummer 4"), ["4"]);
    assert_sound(&f.raw());
}

/// Text from a web page has them within words.
#[test]
fn characters_nobody_sees_hide_no_word() {
    for c in ['\u{ad}', '\u{200b}', '\u{200c}', '\u{200d}', '\u{200e}', '\u{200f}', '\u{2060}', '\u{feff}'] {
        let f = fixture();
        let hidden = |word: &str| format!("Der {}", word.chars().flat_map(|letter| [letter, c]).collect::<String>());
        f.agent(|e| {
            e.insert(Table::Note, row(json!({"id": "a", "title": hidden("Reise"), "body": hidden("Käse")})))?;
            list(e, "Einkauf")?;
            let (title, description, remark) = (hidden("Hafer"), hidden("Zucker"), hidden("Angebot"));
            e.insert(Table::Task, row(json!({"id": "t", "list_id": "Einkauf", "title": title, "description": description, "remark": remark})))
        });
        for (table, id, words) in [(Table::Note, "a", &["reise", "kase"][..]), (Table::Task, "t", &["hafer", "zucker", "angebot"])] {
            for word in words {
                assert_eq!(search(&f, table, word), [id], "{word} {c:?}");
            }
        }
        // the text itself keeps them
        assert_eq!(f.read(|r| r.need(Table::Note, "a")).unwrap()["body"], hidden("Käse"));
        // what went in goes out again
        let (changed, _) = f.agent(|e| set(e, Table::Note, "a", json!({"body": hidden("Brot")})));
        assert!(search(&f, Table::Note, "kase").is_empty());
        assert_eq!(search(&f, Table::Note, "brot"), ["a"]);
        assert_sound(&f.raw());
        f.undo(&changed).unwrap();
        assert_eq!(search(&f, Table::Note, "kase"), ["a"]);
        f.agent(|e| e.delete(Table::Task, "t"));
        assert!(search(&f, Table::Task, "angebot").is_empty());
        assert_sound(&f.raw());
    }
}

#[test]
fn follows_a_change_of_each_text_alone() {
    let f = fixture();
    f.agent(|e| {
        e.insert(Table::Note, row(json!({"id": "a", "title": "Milch", "body": "Milch"})))?;
        list(e, "Einkauf")?;
        e.insert(Table::Task, row(json!({"id": "t", "list_id": "Einkauf", "title": "Milch", "description": "Milch", "remark": "Milch"})))
    });
    for (table, id, columns) in [(Table::Note, "a", &["title", "body"][..]), (Table::Task, "t", &["title", "description", "remark"])] {
        for column in columns {
            assert_eq!(search(&f, table, "milch"), [id], "{column} is not the last one");
            f.agent(|e| set(e, table, id, json!({*column: format!("Neu {column}")})));
            assert_eq!(search(&f, table, &format!("neu {column}")), [id]);
            assert_sound(&f.raw());
        }
        assert!(search(&f, table, "milch").is_empty());
    }
}
