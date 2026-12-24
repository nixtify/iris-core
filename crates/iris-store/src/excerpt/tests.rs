use super::*;
use crate::notes::note;
use crate::search::phrases;
use crate::text::is_invisible;
use crate::workspace::Origin;
use crate::Workspace;

/// The words marked with brackets.
fn show(line: &str, words: &[&str]) -> String {
    let words: Vec<String> = words.iter().map(|word| fold_search(word)).collect();
    let words: Vec<Sought> = words.iter().map(|word| Sought::anywhere(word)).collect();
    marked(line, &words).iter().map(|piece| if piece.hit { format!("[{}]", piece.text) } else { piece.text.clone() }).collect()
}

fn around(text: &str, word: &str) -> String {
    show(&excerpt(text, Sought::anywhere(&fold_search(word))).unwrap(), &[word])
}

#[test]
fn every_spelling_of_a_word_is_marked() {
    for (line, word, expected) in [
        ("Lange Straße 5", "strasse", "Lange [Straße] 5"),
        ("LANGE STRASSE 5", "straße", "LANGE [STRASSE] 5"),
        ("Käse, Ka\u{308}se und KÄSE", "kase", "[Käse], [Ka\u{308}se] und [KÄSE]"),
        ("Hafermilch und Milchreis", "MILCH", "Hafer[milch] und [Milch]reis"),
        ("Spaß", "ös", "Spaß"),
        // half of a "ß" cannot be marked
        ("Spaß", "as", "Sp[aß]"),
        ("Do\u{ad}nau\u{ad} 1", "donau", "[Do\u{ad}nau\u{ad}] 1"),
        ("aaaa", "aa", "[aaaa]"),
        ("か が", "か", "[か] が"),
        ("Die 👨\u{200d}👩\u{200d}👧 kommt", "👩", "Die [👨\u{200d}👩\u{200d}👧] kommt"),
        ("", "a", ""),
    ] {
        assert_eq!(show(line, &[word]), expected);
    }
}

#[test]
fn several_words_are_marked_and_run_together() {
    assert_eq!(show("Milchreis mit Zimt", &["reis", "milch", "zimt", "chr"]), "[Milchreis] mit [Zimt]");
    assert_eq!(show("Brot", &["milch"]), "Brot");
}

#[test]
fn an_excerpt_is_one_line_around_the_word() {
    assert_eq!(around("Milch", "milch"), "[Milch]");
    assert_eq!(around("\r\n  Brot,\r\n\r\n- Milch\t und\nEier \n", "milch"), "Brot, - [Milch] und Eier");
    // nothing to see is nothing left out
    assert_eq!(around(&format!("{}Milch{}", "\n".repeat(200), " \t".repeat(200)), "milch"), "[Milch]");
    let filler = "Lorem ipsum dolor sit amet. ".repeat(10);
    // at the beginning, in the middle and at the end there is about as much to read
    let lines = [format!("Milch {filler}"), format!("{filler}Milch {filler}"), format!("{filler}Milch")].map(|text| around(&text, "milch"));
    assert_eq!(lines[0], "[Milch] Lorem ipsum dolor sit amet. Lorem ipsum dolor sit amet. Lorem ipsum dolor sit amet. Lorem ipsum dolor sit amet.…");
    assert_eq!(lines[1], "…sit amet. Lorem ipsum dolor sit amet. [Milch] Lorem ipsum dolor sit amet. Lorem ipsum dolor sit amet. Lorem ipsum…");
    assert_eq!(lines[2], "…Lorem ipsum dolor sit amet. Lorem ipsum dolor sit amet. Lorem ipsum dolor sit amet. Lorem ipsum dolor sit amet. [Milch]");
}

#[test]
fn a_text_without_spaces_is_cut_between_characters() {
    let family = "👨\u{200d}👩\u{200d}👧";
    for more in ["", "a", "ab", "abc"] {
        let line = around(&format!("{}{more}Milch{more}{}", family.repeat(50), family.repeat(50)), "milch");
        assert_eq!(line.replace(family, ""), format!("…{more}[Milch]{more}…"));
    }
    // a word longer than an excerpt is shown whole
    let address = format!("https://example.org/{}", "a/".repeat(100));
    assert_eq!(around(&format!("Siehe {address} dort"), &address), format!("…[{address}]…"));
}

#[test]
fn a_word_far_behind_is_found() {
    // the text is folded in steps: the word stands around the end of each
    for before in (100..500).chain(3_800..4_200).chain(7_800..8_100) {
        let text = format!("{}Wasserstraße", "ä".repeat(before));
        assert_eq!(first(&text, Sought::anywhere("wasserstrasse")), Some(2 * before..text.len()));
    }
    assert_eq!(first(&"a".repeat(10_000), Sought::anywhere("b")), None);
}

#[test]
fn a_short_word_counts_where_a_word_or_a_number_begins() {
    for (text, word, expected) in [
        ("Kamera am Amt", "am", "Kamera [am] [Am]t"),
        ("2kg Mehl, 12 kg", "kg", "2[kg] Mehl, 12 [kg]"),
        ("12 um 2,5 und 22", "2", "12 um [2],5 und [2]2"),
        ("(Öl) **öl** _ÖL_ Möl", "ol", "([Öl]) **[öl]** _[ÖL]_ Möl"),
        ("12€ oder 3 €", "€", "12[€] oder 3 [€]"),
        ("Do\u{ad}am a\u{301}m", "am", "Do\u{ad}am [a\u{301}m]"),
    ] {
        let marked: String = marked(text, &[Sought::beginning(word)]).iter().map(|piece| if piece.hit { format!("[{}]", piece.text) } else { piece.text.clone() }).collect();
        assert_eq!(marked, expected);
        assert!(Sought::beginning(word).is_in(text));
    }
    assert!(!Sought::beginning("am").is_in("Kamera, Programm"));
    // far behind, after many places that do not count
    for before in 4_000..4_010 {
        let text = format!("{}{}", "Kam".repeat(before), " am");
        assert_eq!(first(&text, Sought::beginning("am")), Some(text.len() - 2..text.len()));
    }
}

/// Numbers that look random and are the same in every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }

    fn text(&mut self, signs: &[&str], most: usize) -> String {
        (0..=self.below(most)).map(|_| signs[self.below(signs.len())]).collect()
    }
}

const SIGNS: [&str; 26] = [
    "a", "A", "ä", "a\u{308}", "s", "S", "ß", "ẞ", "ss", "e", "é", " ", " ", "\n", "\r\n", "\t", "\0", "\u{ad}", "\u{200d}", "\u{301}", "👩", "👍\u{1f3fd}",
    "🇩", "が", "İ", "\u{2800}",
];

/// Whatever is in the text and wherever it is cut: the pieces are the line, one after the other in turn.
#[test]
fn pieces_make_up_the_line() {
    let mut dice = Dice(7);
    let mut shown = 0;
    for _ in 0..3_000 {
        let text = dice.text(&SIGNS, 300);
        let words: Vec<String> = (0..2).map(|_| fold_search(&dice.text(&SIGNS, 3))).filter(|word| !word.is_empty()).collect();
        let words: Vec<Sought> = words.iter().map(|word| if dice.below(2) == 0 { Sought::anywhere(word) } else { Sought::beginning(word) }).collect();
        for line in words.iter().filter_map(|word| excerpt(&text, *word)).chain([text.clone()]) {
            let pieces = marked(&line, &words);
            assert_eq!(pieces.iter().map(|piece| piece.text.as_str()).collect::<String>(), line, "{text:?} {words:?}");
            assert!(pieces.windows(2).all(|two| two[0].hit != two[1].hit) && pieces.iter().all(|piece| !piece.text.is_empty()));
        }
        for word in words {
            let Some(line) = excerpt(&text, word) else { continue };
            assert!(!line.contains(|c: char| c.is_control()) && line.chars().count() <= LENGTH, "{line:?}");
            assert!(marked(&line, &[word]).iter().any(|piece| piece.hit), "{text:?} {word:?} {line:?}");
            shown += 1;
        }
    }
    assert!(shown > 1_000, "{shown}");
}

/// What the index of the search finds is marked here too, so a hit in a text has an excerpt.
#[test]
fn everything_the_index_marks_is_marked() {
    let ws = Workspace::in_memory().unwrap();
    let step = ws.begin_step(Origin::Agent, None, "").unwrap();
    let mut dice = Dice(11);
    let signs = ["a", "A", "ä", "a\u{308}", "s", "S", "ß", "ẞ", "É", "\u{ad}", "\u{200d}", " ", "👩", "İ"];
    // the text of a note with the marks of the index, when it finds the word there
    let highlight = "SELECT highlight(note_fts, 1, char(1), char(2)) FROM note_fts WHERE note_fts MATCH ?1 AND rowid = (SELECT doc FROM note WHERE id = ?2)";
    let mut compared = 0;
    for _ in 0..5_000 {
        let (text, word) = (dice.text(&signs, 40), dice.text(&signs[..11], 3));
        let theirs = ws.try_edit(&step, |e| {
            let id = note::create(e, None, "x", &text)?;
            let theirs = e.rows(highlight, [&phrases(&word), &id], |r| r.get::<_, String>(0))?.pop();
            note::delete(e, &id)?;
            Ok(theirs)
        });
        let Some(theirs) = theirs.unwrap() else { continue };
        let word = fold_search(&word);
        assert!(excerpt(&text, Sought::anywhere(&word)).is_some(), "{text:?} {word:?}");
        let ours = marked(&text, &[Sought::anywhere(&word)]);
        // the index has the text without what nobody sees
        let mut ours = ours.iter().flat_map(|piece| piece.text.chars().filter(|c| !is_invisible(*c)).map(|_| piece.hit));
        let mut inside = false;
        for c in theirs.chars() {
            match c {
                '\u{1}' | '\u{2}' => inside = c == '\u{1}',
                _ => assert!(ours.next().unwrap() || !inside, "{text:?} {theirs:?}"),
            }
        }
        compared += 1;
    }
    assert!(compared > 200, "{compared}");
}
