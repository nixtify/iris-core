use super::*;

fn found(f: &Fixture, query: &str) -> Vec<String> {
    f.look(|r| search(r, query)).into_iter().map(|item| item.content.title).collect()
}

fn add(f: &Fixture, list: &str, title: &str, description: &str, remark: &str) -> String {
    let content = Content { description: description.into(), remark: remark.into(), ..Content::titled(title) };
    f.change(|e| item::create(e, Target::List(list), &content))
}

#[test]
fn finds_parts_of_words_in_all_lists_and_texts() {
    let f = fixture();
    let (shopping, school) = (f.list("Einkauf"), f.list("Schule"));
    add(&f, &shopping, "Hafermilch", "", "im Angebot");
    add(&f, &school, "Referat", "Thema: **Milch** und Käse", "");
    // a hit in the title comes first, although the other item is newer
    assert_eq!(found(&f, "MILCH"), ["Hafermilch", "Referat"]);
    assert_eq!(found(&f, "angebot"), ["Hafermilch"]);
    assert_eq!(found(&f, "referat kase"), ["Referat"]);
    assert_eq!(found(&f, "referat angebot"), [""; 0]);
    let milk = f.look(|r| search(r, "hafer")).remove(0).id;
    f.undone(|e| item::delete(e, &[&milk], false));
    assert_eq!(found(&f, "hafer"), ["Hafermilch"]);
}

/// Rule V5: the index knows no words under three characters.
#[test]
fn short_words_alone_are_found_in_titles() {
    let f = fixture();
    let list = f.list("Einkauf");
    add(&f, &list, "Käse", "Öl", "Öl");
    add(&f, &list, "Öl", "", "");
    assert_eq!(found(&f, "Ä"), ["Käse"]);
    assert_eq!(found(&f, "ö"), ["Öl"]);
    assert_eq!(found(&f, "öl"), ["Öl"]);
}

#[test]
fn short_words_beside_a_longer_one_are_found_in_both_texts() {
    let f = fixture();
    let list = f.list("Einkauf");
    add(&f, &list, "Mehl", "2 kg", "am Montag");
    add(&f, &list, "Mehl", "500 g", "Kamera");
    for query in ["2 kg mehl", "mehl am", "am 2 mehl"] {
        let hits = f.look(|r| hits(r, query));
        assert_eq!((hits.total, hits.first[0].row.content.description.as_str(), hits.left_out.len()), (1, "2 kg", 0), "{query}");
    }
    let without = f.look(|r| hits(r, "mehl 3 kg"));
    assert_eq!((without.total, without.left_out), (2, vec!["3".to_string(), "kg".into()]));
}

#[test]
fn a_query_without_words_is_refused() {
    let f = fixture();
    for query in ["", " \n"] {
        assert_eq!(f.refused(|e| search(e, query)), Refusal::invalid("query"));
    }
}

#[test]
fn done_items_are_found_too() {
    let f = fixture();
    let list = f.list("Einkauf");
    let id = add(&f, &list, "Milch", "", "");
    f.change(|e| item::complete(e, &id));
    let items = f.look(|r| search(r, "milch"));
    assert_eq!(titles(&items), ["Milch"]);
    assert!(items[0].completed_at.is_some());
}

#[test]
fn a_word_with_both_spellings_is_found_in_a_text() {
    let f = fixture();
    let list = f.list("Schule");
    add(&f, &list, "Abholen", "Wasserstraße 5", "");
    add(&f, &list, "Training", "", "Fußballpass");
    for query in ["Wasserstraße", "WASSERSTRASSE", "waßerstraße"] {
        assert_eq!(found(&f, query), ["Abholen"], "{query}");
    }
    assert_eq!(found(&f, "fussballpass"), ["Training"]);
}
