use super::*;

const LONG: Duration = Duration::from_secs(60);

/// A line as `-` or `+` and its text, the marked words in brackets.
fn shown(old: &str, new: &str) -> Vec<(usize, usize, Vec<String>)> {
    let Comparison::Places(places) = compare(old, new, LONG) else { panic!("took too long") };
    let line = |line: Line| {
        let side = match line.side {
            Side::Both => " ",
            Side::Old => "-",
            Side::New => "+",
        };
        let pieces: String = line.pieces.into_iter().map(|(marked, text)| if marked { format!("[{text}]") } else { text }).collect();
        format!("{side}{pieces}")
    };
    places.into_iter().map(|place| (place.old_first, place.new_first, place.lines.into_iter().map(line).collect())).collect()
}

fn count(old: &str, new: &str) -> usize {
    changed_lines(old, new, Instant::now() + LONG)
}

#[test]
fn words_are_marked_in_a_line_that_changed() {
    let (old, new) = ("# Kuchen\n3 Eier und 200 g Mehl\n- [ ] Form", "# Kuchen\n4 Eier und 200 g Mehl\n- [ ] Form\n- [ ] Ofen");
    let expected = [" # Kuchen", "-[3] Eier und 200 g Mehl", "+[4] Eier und 200 g Mehl", " - [ ] Form", "+- [ ] Ofen"];
    assert_eq!(shown(old, new), [(1, 1, expected.map(String::from).to_vec())]);
    assert_eq!(count(old, new), 2);
}

#[test]
fn lines_far_from_a_change_are_left_out() {
    let text = |marks: [&str; 2]| (1..=30).map(|n| format!("Zeile {n}{}\n", if n == 5 { marks[0] } else if n == 25 { marks[1] } else { "" })).collect::<String>();
    let places = shown(&text(["", ""]), &format!("ganz neu\n{}", text([" a", " b"])));
    // the first two are so close that they are one
    assert_eq!(places.iter().map(|(old, new, lines)| (*old, *new, lines.len())).collect::<Vec<_>>(), [(1, 1, 10), (22, 23, 8)]);
}

#[test]
fn the_end_of_a_line_is_no_difference() {
    for (old, new) in [("a\r\nb\r\n", "a\nb"), ("", ""), ("a", "a\n")] {
        assert_eq!((shown(old, new).len(), count(old, new)), (0, 0), "{old:?}");
    }
    assert_eq!(shown("a", "a\nb"), [(1, 1, vec![" a".to_string(), "+b".to_string()])]);
}

#[test]
fn a_text_that_comes_or_goes_is_new_or_gone_as_a_whole() {
    assert_eq!(shown("", "a\nb"), [(1, 1, vec!["+a".to_string(), "+b".to_string()])]);
    assert_eq!(shown("a\n\nb", ""), [(1, 1, vec!["-a".to_string(), "-".to_string(), "-b".to_string()])]);
    assert_eq!((count("", "a\nb"), count("a\n\nb", ""), count("a\nb", "c\nd\ne")), (2, 3, 3));
}

/// The lines of both sides are the two texts, whatever was marked in them.
#[test]
fn nothing_gets_lost_in_the_pieces() {
    let words = ["Milch", "Brot,", "ä", "👨‍👩‍👧", "**fett**", " ", "\t", "x"];
    let mut seed = 7_u64;
    let mut dice = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    for _ in 0..300 {
        let mut text = |lines: usize| -> Vec<String> { (0..lines).map(|_| (0..dice(5)).map(|_| words[dice(words.len())]).collect::<Vec<_>>().join(" ")).collect() };
        let (old, new) = (text(4), text(5));
        // few enough lines that none is left out
        let Comparison::Places(places) = compare(&old.join("\n"), &new.join("\n"), LONG) else { panic!("took too long") };
        assert!(places.iter().flat_map(|p| &p.lines).flat_map(|l| &l.pieces).all(|(_, text)| !text.is_empty()));
        let side = |leave: Side| -> Vec<String> {
            places.iter().flat_map(|p| &p.lines).filter(|l| l.side != leave).map(|l| l.pieces.iter().map(|(_, text)| text.as_str()).collect()).collect()
        };
        let trimmed = |mut lines: Vec<String>| {
            // `lines` gives no line for an empty last one
            if lines.last().is_some_and(String::is_empty) {
                lines.pop();
            }
            lines
        };
        if !places.is_empty() {
            assert_eq!((side(Side::New), side(Side::Old)), (trimmed(old), trimmed(new)));
        }
    }
}

#[test]
fn what_takes_too_long_comes_whole() {
    assert_eq!(compare("a", "b", Duration::ZERO), Comparison::Whole { old: "a".into(), new: "b".into() });
}

/// Texts that share no line, far larger than a note is.
#[test]
fn a_large_text_does_not_block() {
    let text = |word: &str| (0..60_000).map(|n| format!("{word} {n}\n")).collect::<String>();
    let start = Instant::now();
    compare(&text("alt"), &text("neu"), PATIENCE);
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}
