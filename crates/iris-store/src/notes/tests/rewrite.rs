//! Replacing whole lines, and lines that are too long for that.

use super::*;

#[test]
fn lines_are_replaced() {
    for (body, first, count, text, expected, total) in [
        ("a\nb\nc", 2, 1, "x\ny", "a\nx\ny\nc", 4),
        ("a\nb\nc", 1, 3, "x", "x", 1),
        ("a\nb\n", 1, 2, "x", "x\n", 1),
        ("a\nb\n", 2, 1, "x\n", "a\nx\n", 2),
        ("a\nb", 2, 1, "x\n", "a\nx\n", 2),
        ("a\nb\nc", 1, 2, "", "c", 1),
        ("a\nb", 2, 1, "", "a\n", 1),
        ("a\r\nb\r\nc", 2, 1, "x\r\ny", "a\nx\ny\nc", 4),
        ("", 1, 1, "x\ny", "x\ny", 2),
    ] {
        let f = fixture();
        let id = f.note(None, "Einkauf", body);
        assert_eq!(f.change(|e| note::rewrite(e, &id, first, count, text)), total, "{body:?}");
        assert_eq!(f.body(&id), expected, "{body:?}");
    }
}

#[test]
fn lines_that_are_not_there_are_refused() {
    let f = fixture();
    let (id, empty) = (f.note(None, "Einkauf", "a\nb\n"), f.note(None, "Leer", ""));
    for (id, first, count, field) in [(&id, 0, 1, "first"), (&id, 3, 1, "first"), (&id, 1, 0, "count"), (&id, 2, 2, "count"), (&id, 2, usize::MAX, "count"), (&empty, 2, 1, "first"), (&empty, 1, 2, "count")] {
        assert_eq!(f.refused(|e| note::rewrite(e, id, first, count, "x")), Refusal::invalid(field), "{first} {count}");
    }
    assert_eq!(f.refused(|e| note::rewrite(e, "weg", 1, 1, "x")), Refusal::not_found("id", "weg"));
}

/// The size is that of the line as JSON, where a quotation mark takes two bytes and the two around the line count.
#[test]
fn a_long_line_is_only_changed_piece_by_piece() {
    let f = fixture();
    let fits = "\"".repeat(3_071);
    let long = format!("{}Mitte {}", "ä".repeat(1_500), "ö".repeat(1_600));
    let id = f.note(None, "Lang", &format!("kurz\n{fits}\n{long}\nEnde"));
    let refusal = Refusal::LongLine { field: "first".into(), at: 3 };
    assert_eq!(refusal.code(), "long_line");
    for (first, count) in [(3, 1), (1, 4), (2, 2)] {
        assert_eq!(f.refused(|e| note::rewrite(e, &id, first, count, "x")), refusal, "{first} {count}");
    }
    let one_more = f.note(None, "Lang", &format!("{fits}a"));
    assert_eq!(f.refused(|e| note::rewrite(e, &one_more, 1, 1, "x")), Refusal::LongLine { field: "first".into(), at: 1 });
    f.change(|e| note::rewrite(e, &id, 2, 1, "auch kurz"));

    // both passages with the 3,072 bytes a tool gets for each
    let (old, new) = (format!("{}Mitte ", "ä".repeat(1_500)), "ü".repeat(1_536));
    f.change(|e| note::replace(e, &id, &old, &new));
    assert_eq!(f.body(&id), format!("kurz\nauch kurz\n{new}{}\nEnde", "ö".repeat(1_600)));
}
