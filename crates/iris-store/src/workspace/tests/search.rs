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
