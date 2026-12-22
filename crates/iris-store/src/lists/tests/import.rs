use super::*;
use crate::SqliteStore;
use iris_core::{Entry, EntryKind, Store};

fn row(id: &str, list: &str, title: &str) -> Entry {
    Entry { collection: list.into(), ..Entry::new(id.into(), EntryKind::ListItem, title, 1_000, "Europe/Berlin") }
}

fn bring(f: &Fixture, entries: &[Entry]) -> usize {
    f.change(|e| import(e, entries, "Liste", "Ohne Titel"))
}

/// Every list with the ids of its items.
fn lists(f: &Fixture) -> Vec<(String, Vec<String>)> {
    let ids = |list: &str| f.contents(list).items.into_iter().map(|line| line.item.id).collect();
    f.look(list::all).into_iter().map(|list| (ids(&list.id), list.name)).map(|(ids, name)| (name, ids)).collect()
}

fn expect(lists: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    lists.iter().map(|(name, ids)| (name.to_string(), ids.iter().map(|id| id.to_string()).collect())).collect()
}

#[test]
fn items_go_to_the_list_of_their_name_and_a_second_run_adds_nothing() {
    let f = fixture();
    let mut done = row("c", "EINKAUF", "15 Brötchen");
    done.pending = false;
    done.created_at = 0;
    let entries = [row("a", "Einkauf", "Milch"), row("b", "Schule", "Heft"), done, Entry::new("n".into(), EntryKind::Note, "keine Liste", 1, "")];
    assert_eq!(bring(&f, &entries), 3);
    let expected = expect(&[("Einkauf", &["a", "c"]), ("Schule", &["b"])]);
    assert_eq!(lists(&f), expected);
    let now = f.now.load(Ordering::Relaxed);
    let (milk, rolls) = (f.get("a"), f.get("c"));
    assert_eq!((milk.content, milk.completed_at, milk.created_at), (Content::titled("Milch"), None, 1_000));
    // no quantity is read out of the text, and a time nobody knows is now
    assert_eq!((rolls.content, rolls.completed_at, rolls.created_at), (Content::titled("15 Brötchen"), Some(now), now));

    let before = f.everything();
    assert_eq!(bring(&f, &entries), 0);
    assert_eq!(f.everything(), before);
}

/// Rule V3: an empty name, one of 100 characters, and two that are the same once they are cut.
#[test]
fn names_that_do_not_fit_lose_no_item() {
    let f = fixture();
    let long = |end: &str| format!("{} {end}", "Sachen für den Umzug ".repeat(4).trim_end());
    let hundred = "ü".repeat(100);
    let entries = [
        row("a", "", "eins"),
        row("b", &hundred, "zwei"),
        row("c", &long("in Köln"), "drei"),
        row("d", &long("in Bonn"), "vier"),
        row("e", "  ", "fünf"),
        row("f", &long("in Bonn"), "sechs"),
    ];
    assert_eq!(bring(&f, &entries), 6);
    let lists = lists(&f);
    let cut = lists[2].0.clone();
    assert!(cut.starts_with("Sachen für den Umzug Sachen"), "{cut}");
    let numbered = &lists[3].0;
    assert!(numbered.ends_with(" (2)") && numbered.starts_with("Sachen für den Umzug"), "{numbered}");
    assert_eq!(lists, expect(&[("Liste", &["a", "e"]), (&"ü".repeat(80), &["b"]), (&cut, &["c"]), (numbered, &["d", "f"])]));
    assert!(lists.iter().all(|(name, _)| (1..=80).contains(&name.chars().count())));
    let before = f.everything();
    assert_eq!(bring(&f, &entries), 0);
    assert_eq!(f.everything(), before);
}

#[test]
fn a_number_is_only_given_when_it_is_free() {
    let f = fixture();
    let a = "a".repeat(90);
    let entries = [row("1", &a, "x"), row("2", &(a.clone() + "b"), "x"), row("3", &(a.clone() + "c"), "x"), row("4", &format!("{} (2)", "a".repeat(76)), "x")];
    assert_eq!(bring(&f, &entries), 4);
    let names: Vec<String> = lists(&f).into_iter().map(|(name, _)| name).collect();
    // the last one is cut as well to make room for its number
    assert_eq!(names, ["a".repeat(80), format!("{} (2)", "a".repeat(76)), format!("{} (3)", "a".repeat(76)), format!("{} (4)", "a".repeat(76))]);
}

#[test]
fn a_list_that_is_there_already_takes_the_items() {
    let f = fixture();
    let id = f.list("einkauf");
    f.item(Target::List(&id), "Brot");
    bring(&f, &[row("a", "Einkauf", "Milch")]);
    assert_eq!(f.picture(&id), ["- Brot", "- Milch"]);
    // items that come later go to the list their name got, not to a new one
    bring(&f, &[row("a", "Einkauf", "Milch"), row("b", "Einkauf", "Käse")]);
    assert_eq!(f.picture(&id), ["- Brot", "- Milch", "- Käse"]);
}

/// Two old lists can want one name: items without a list and a list called like the one for them, or names that are the
/// same once they are cut. Which of the two got the number has to hold for rows that come later, too.
#[test]
fn a_later_run_puts_items_where_the_first_one_put_their_list() {
    let long = |end: &str| format!("{}{end}", "a".repeat(90));
    let (cut, second, third) = ("a".repeat(80), format!("{} (2)", "a".repeat(76)), format!("{} (3)", "a".repeat(76)));
    let first = [row("a", "Liste", "x"), row("b", "", "x"), row("c", &long("b"), "x"), row("d", &long("c"), "x")];
    let later = [row("e", "", "x"), row("f", &long("c"), "x"), row("g", &long("d"), "x"), row("h", "liste", "x"), row("i", &long("b"), "x")];
    let expected = expect(&[("Liste", &["a", "h"]), ("Liste (2)", &["b", "e"]), (&cut, &["c", "i"]), (&second, &["d", "f"]), (&third, &["g"])]);
    // the new rows may stand behind the old ones or before them
    for entries in [[&first[..], &later].concat(), [&later[..], &first].concat()] {
        let f = fixture();
        assert_eq!(bring(&f, &first), 4);
        assert_eq!(bring(&f, &entries), 5);
        assert_eq!(lists(&f), expected);
    }
}

/// An item that was moved says nothing about the list it came from.
#[test]
fn a_later_run_does_not_follow_items_that_were_moved() {
    // "Einkauf" loses its only item, "Liste" one of three, and the items without a list one of three or of two
    for unnamed in [&["d", "e", "f"][..], &["d", "e"]] {
        let f = fixture();
        let mut entries = vec![row("a", "Einkauf", "x"), row("b", "Schule", "x")];
        entries.extend(["c", "j", "k"].map(|id| row(id, "Liste", "x")));
        entries.extend(unnamed.iter().map(|id| row(id, "", "x")));
        bring(&f, &entries);
        for (id, to) in [("a", "Schule"), ("d", "Liste"), ("j", "Liste (2)")] {
            let to = f.look(|r| list::find(r, to)).unwrap().id;
            f.change(|e| item::move_to(e, id, Target::List(&to)));
        }
        entries.extend([row("g", "Einkauf", "x"), row("h", "", "x"), row("i", "Liste", "x")]);
        bring(&f, &entries);
        let stayed = [&unnamed[1..], &["j", "h"]].concat();
        let expected = [("Einkauf", &["g"][..]), ("Schule", &["b", "a"]), ("Liste", &["c", "k", "d", "i"]), ("Liste (2)", &stayed)];
        assert_eq!(lists(&f), expect(&expected));
    }
}

#[test]
fn an_unusual_text_is_kept() {
    let f = fixture();
    let long = "Wort ".repeat(150);
    let entries = [row("a", "x", " \u{200b}"), row("b", "x", "zwei\nZeilen"), row("c", "x", &long), row("d", "x", "um\u{202e}gedreht")];
    assert_eq!(bring(&f, &entries), 4);
    assert_eq!(f.get("a").content.title, "Ohne Titel");
    assert_eq!(f.get("b").content, Content::titled("zwei Zeilen"));
    let item = f.get("c").content;
    assert!(long.starts_with(&item.title) && item.title.chars().count() <= 500);
    assert_eq!(item.description, long);
    assert_eq!(f.get("d").content, Content::titled("umgedreht"));
}

#[test]
fn a_file_of_the_old_store_arrives_whole() {
    let old = SqliteStore::in_memory().unwrap();
    for n in 0..40 {
        old.put(row(&n.to_string(), ["Einkauf", "Schule", ""][n % 3], &format!("Eintrag {n}")));
    }
    let entries = old.export(EntryKind::ListItem).unwrap();
    let f = fixture();
    assert_eq!(bring(&f, &entries), 40);
    for (n, (name, ids)) in lists(&f).into_iter().enumerate() {
        assert_eq!(name, ["Einkauf", "Schule", "Liste"][n]);
        let expected: Vec<String> = (0..40).filter(|i| i % 3 == n).map(|i| i.to_string()).collect();
        assert_eq!(ids, expected, "in the order of the old rows");
    }
    assert!(entries.iter().all(|entry| f.get(&entry.id).content.title == entry.title));
}
