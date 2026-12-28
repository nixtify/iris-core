//! Cutting on its own: what is shown, what stays, and that the parts together are the whole.

use super::*;

const ROOM: usize = 6_000;

fn fields(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn cut(value: Value, room: usize) -> (Value, Option<Value>) {
    let part = result(&fields(value), room);
    assert!(size(&part.shown) <= room, "{} of {room}: {}", size(&part.shown), json!(part.shown));
    (Value::Object(part.shown), part.rest.map(Value::Object))
}

fn timers(count: usize) -> Vec<Value> {
    (0..count).map(|n| json!({"id": format!("t{n:03}"), "label": "Brötchen", "left_seconds": 600 + n})).collect()
}

/// Reads on until nothing is left.
fn parts(value: Value, room: usize) -> Vec<Value> {
    let mut out = Vec::new();
    let mut left = Some(fields(value));
    while let Some(fields) = left {
        let part = result(&fields, room);
        assert!(size(&part.shown) <= room, "{}", json!(part.shown));
        assert!(part.new, "no progress with {} bytes in {room}: {}", size(&fields), json!(part.shown));
        out.push(Value::Object(part.shown));
        left = part.rest;
    }
    out
}

#[test]
fn a_result_that_fits_to_the_byte_stays_and_one_more_byte_cuts_it() {
    let whole = json!({"ok": true, "timers": timers(20)});
    let bytes = whole.to_string().len();
    assert_eq!(cut(whole.clone(), bytes), (whole.clone(), None));
    let (shown, rest) = cut(whole, bytes - 1);
    let (shown, rest) = (shown["timers"].as_array().unwrap().len(), rest.unwrap()["timers"].as_array().unwrap().len());
    assert!(shown < 20 && shown + rest == 20, "{shown} + {rest}");
}

#[test]
fn a_list_loses_whole_entries_from_its_end_and_says_how_many() {
    let all = timers(30);
    let (shown, rest) = cut(json!({"ok": true, "timers": all, "sound": "bell"}), 700);
    let count = shown["timers"].as_array().unwrap().len();
    assert!(count > 3 && count < 30);
    assert_eq!(shown, json!({"ok": true, "timers": all[..count], "timers_left_out": 30 - count, "timers_total": 30, "sound": "bell"}));
    assert_eq!(rest.unwrap(), json!({"timers": all[count..], "timers_total": 30}));
}

#[test]
fn a_later_part_keeps_the_total_and_counts_what_is_still_missing() {
    let parts = parts(json!({"ok": true, "timers": timers(30)}), 700);
    assert!(parts.len() > 2);
    let mut read = 0;
    for part in &parts {
        read += part["timers"].as_array().unwrap().len();
        assert_eq!(part["timers_total"], 30);
        assert_eq!(part.get("timers_left_out").and_then(Value::as_u64).unwrap_or(0), 30 - read as u64);
    }
    assert_eq!(read, 30);
}

#[test]
fn without_room_there_is_the_number_and_never_an_empty_list() {
    let far = json!({"text": "ä".repeat(500)});
    let (shown, rest) = cut(json!({"ok": false, "error": "ambiguous", "message": "Welcher?", "choices": [far, far]}), 200);
    assert_eq!(shown, json!({"ok": false, "error": "ambiguous", "message": "Welcher?", "choices_left_out": 2, "choices_total": 2}));
    assert_eq!(rest.unwrap()["choices"], json!([far, far]));
}

#[test]
fn what_a_skill_left_out_itself_counts_in_the_total() {
    let (shown, _) = cut(json!({"ok": false, "error": "ambiguous", "choices": timers(20), "more": 5}), 600);
    assert_eq!((&shown["choices_total"], &shown["more"]), (&json!(25), &json!(5)));
    // with two lists nobody can tell which one it means
    let (shown, _) = cut(json!({"ok": true, "a": timers(20), "b": timers(21), "more": 5}), 600);
    assert_eq!((&shown["a_total"], &shown["b_total"]), (&json!(20), &json!(21)));
}

#[test]
fn a_long_list_does_not_push_out_the_short_ones_beside_it() {
    let (shown, _) = cut(json!({"ok": true, "events": timers(300), "weather": {"low": 2, "high": 7}, "reminders": timers(3)}), ROOM);
    assert_eq!((&shown["weather"], &shown["reminders"]), (&json!({"low": 2, "high": 7}), &json!(timers(3))));
    assert_eq!(shown["events_total"], 300);
}

#[test]
fn a_text_ends_after_a_word_and_the_parts_are_the_whole_text() {
    let text = "Größere Übungen für Äpfel und Öfen \"heute\".\n".repeat(400);
    let parts = parts(json!({"ok": true, "text": text}), ROOM);
    assert!(parts.len() > 2);
    let (last, first) = parts.split_last().unwrap();
    assert!(first.iter().all(|p| p["text_cut"] == true) && last.get("text_cut").is_none());
    let words: Vec<&str> = parts.iter().flat_map(|p| p["text"].as_str().unwrap().split_whitespace()).collect();
    assert_eq!(words, text.split_whitespace().collect::<Vec<_>>());
    assert!(size(&parts[0]) > ROOM - 100, "the room is used");
}

#[test]
fn a_text_without_a_space_is_cut_between_two_characters() {
    for letter in ["ä", "😀", "\u{1}", "\\", "7"] {
        let text = letter.repeat(5_000);
        let parts = parts(json!({"ok": true, "text": text}), ROOM);
        assert_eq!(parts.iter().map(|p| p["text"].as_str().unwrap()).collect::<String>(), text);
    }
}

#[test]
fn a_phone_number_is_never_taken_apart() {
    let line = "Ruf an: 0176 123 45 67 (Büro)";
    for before in 0..60 {
        let text = format!("{}{line} {}", "x".repeat(before), "Wort ".repeat(60));
        let (shown, rest) = split(&text, 72).unwrap();
        assert!(shown.contains("0176 123 45 67") || rest.contains("0176 123 45 67"), "{shown} | {rest}");
    }
    // one number per line: between the lines is a good place
    let list = "0176 1234567\n".repeat(20);
    assert!(split(&list, 100).unwrap().0.lines().all(|l| l == "0176 1234567"));
}

#[test]
fn an_entry_too_large_for_any_part_is_opened_and_keeps_its_name() {
    let mail = json!({"from": "Alex", "text": "Wort ".repeat(3_000)});
    let parts = parts(json!({"ok": true, "notifications": [mail, {"from": "Sam", "text": "Hallo"}]}), ROOM);
    assert!(parts.len() > 2);
    let words: usize = parts.iter().map(|p| p["notifications"][0]["text"].as_str().unwrap().split_whitespace().count()).sum();
    assert_eq!(words, 3_000);
    for part in &parts {
        assert_eq!((&part["notifications"][0]["from"], &part["notifications_total"]), (&json!("Alex"), &json!(2)));
    }
    assert_eq!((&parts[0]["notifications"][0]["text_cut"], &parts[0]["notifications_left_out"]), (&json!(true), &json!(1)));
    assert_eq!(parts.last().unwrap()["notifications"][1]["from"], "Sam");
}

#[test]
fn an_entry_that_fits_a_later_part_is_not_opened() {
    let note = |n: usize| json!({"id": n, "text": "Wort ".repeat(700)});
    let (shown, rest) = cut(json!({"ok": true, "notes": [note(1), note(2)]}), ROOM);
    assert_eq!((&shown["notes"], &shown["notes_left_out"]), (&json!([note(1)]), &json!(1)));
    let (none, _) = cut(rest.unwrap(), 1_000);
    assert_eq!(none, json!({"notes_left_out": 1, "notes_total": 2}));
}

#[test]
fn a_list_in_a_list_is_cut_by_days_and_a_huge_day_by_lessons() {
    let day = |date: &str, count: usize| json!({"date": date, "lessons": (0..count).map(|n| json!({"n": n, "subject": "Mathe", "room": "A12"})).collect::<Vec<_>>()});
    let week: Vec<Value> = ["mon", "tue", "wed"].map(|d| day(d, 60)).to_vec();
    let (shown, _) = cut(json!({"ok": true, "days": week}), ROOM);
    assert_eq!(shown, json!({"ok": true, "days": week[..2], "days_left_out": 1, "days_total": 3}));
    let parts = parts(json!({"ok": true, "days": [day("mon", 400), day("tue", 2)]}), ROOM);
    let monday: usize = parts.iter().filter(|p| p["days"][0]["date"] == "mon").map(|p| p["days"][0]["lessons"].as_array().unwrap().len()).sum();
    assert_eq!((monday, &parts[0]["days"][0]["lessons_total"], &parts[0]["days_left_out"]), (400, &json!(400), &json!(1)));
}

#[test]
fn a_huge_text_or_list_in_a_list_says_that_it_is_cut() {
    let (shown, _) = cut(json!({"ok": true, "lines": ["Wort ".repeat(2_000), "b"]}), ROOM);
    assert_eq!((&shown["lines_cut"], &shown["lines_left_out"], &shown["lines_total"]), (&json!(true), &json!(1), &json!(2)));
    let (shown, _) = cut(json!({"ok": true, "rows": [vec![1; 9_000]]}), ROOM);
    assert_eq!((&shown["rows_cut"], shown.get("rows_left_out"), &shown["rows_total"]), (&json!(true), None, &json!(1)));
}

#[test]
fn very_many_values_or_lists_come_in_parts_too() {
    let values: Map<String, Value> = (0..2_000).map(|n| (format!("key{n}"), json!(n))).collect();
    let parts_of_values = parts(Value::Object(values.clone()), ROOM);
    assert!(parts_of_values[0][VALUES_CUT] == true);
    let read: Map<String, Value> = parts_of_values.iter().flat_map(|p| p.as_object().unwrap().clone()).filter(|(k, _)| k != VALUES_CUT).collect();
    assert_eq!(read, values);
    let lists: Map<String, Value> = (0..300).map(|n| (format!("list{n}"), json!(timers(2)))).collect();
    let read: usize = parts(Value::Object(lists), ROOM).iter().flat_map(|p| p.as_object().unwrap().values().filter_map(Value::as_array).map(Vec::len).collect::<Vec<_>>()).sum();
    assert_eq!(read, 600);
}

/// A small generator of its own, so that a failure can be repeated by its seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }

    /// Texts are words with a number of their own, so that each can be found again.
    fn value(&mut self, depth: usize, next: &mut usize) -> Value {
        let mut words = |dice: &mut Self, most: usize| {
            let count = 1 + dice.below(most);
            let words: Vec<String> = (0..count).map(|_| { *next += 1; format!("Wört{next}") }).collect();
            json!(words.join([" ", "\n", " \"", ", "][dice.below(4)]))
        };
        match self.below(if depth == 0 { 4 } else { 8 }) {
            0 | 1 => words(self, 4),
            2 => words(self, 60),
            3 => {
                let most = [2_500, 10, 10, 10][self.below(4)];
                words(self, most)
            }
            4 | 5 => {
                let count = self.below(if depth > 1 { 9 } else { 30 });
                Value::Array((0..count).map(|_| self.value(depth - 1, next)).collect())
            }
            _ => {
                let count = self.below(7);
                Value::Object((0..count).map(|n| (format!("f{n}"), self.value(depth - 1, next))).collect())
            }
        }
    }
}

fn words(value: &Value, out: &mut std::collections::BTreeSet<String>) {
    match value {
        Value::String(s) => out.extend(s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string)),
        Value::Array(a) => a.iter().for_each(|v| words(v, out)),
        Value::Object(o) => o.values().for_each(|v| words(v, out)),
        _ => {}
    }
}

#[test]
fn whatever_the_result_no_word_is_lost_and_every_part_fits() {
    let mut cut = 0;
    for seed in 0..80 {
        let (mut dice, mut next) = (Dice(seed), 0);
        let whole = json!({"ok": true, "a": dice.value(3, &mut next), "b": dice.value(2, &mut next), "c": dice.value(1, &mut next)});
        let parts = parts(whole.clone(), ROOM);
        cut += usize::from(parts.len() > 1);
        let (mut expected, mut read) = Default::default();
        words(&whole, &mut expected);
        parts.iter().for_each(|p| words(p, &mut read));
        assert!(expected == read, "seed {seed}: {} of {} words", read.len(), expected.len());
    }
    assert!(cut > 25, "{cut} were cut");
}

#[test]
fn with_little_room_nothing_is_lost_either() {
    for seed in 0..300 {
        let (mut dice, mut next) = (Dice(seed), 0);
        let whole = json!({"ok": true, "a": dice.value(2, &mut next), "b": dice.value(2, &mut next), "c": dice.value(1, &mut next)});
        let (shown, rest) = cut(whole.clone(), 500 + dice.below(ROOM - 500));
        let (mut expected, mut there) = Default::default();
        words(&whole, &mut expected);
        words(&shown, &mut there);
        rest.iter().for_each(|r| words(r, &mut there));
        assert!(expected == there, "seed {seed}: {shown}");
    }
}

#[test]
fn a_short_name_is_not_taken_apart() {
    for name in ["Li Wu", "Bo Ek"] {
        for before in 0..60 {
            let text = format!("{} hat {name} angerufen und {}", "x".repeat(20 + before), "wort ".repeat(40));
            let (begin, rest) = split(&text, 60).unwrap();
            assert!(begin.contains(name) || rest.contains(name), "{begin}|{rest}");
        }
    }
    // a text of nothing else is still cut
    let names = "Li Wu ".repeat(40);
    assert!(split(&names, 60).is_some_and(|(begin, rest)| !begin.is_empty() && !rest.is_empty()));
}

/// A pasted key, a long address or Chinese has no space to end at. Looking for one must not take longer with every letter.
#[test]
fn a_long_text_without_a_space_is_cut_at_once() {
    for piece in ["aGVsbG8=", "汉字汉字"] {
        let text = piece.repeat(20_000);
        let started = std::time::Instant::now();
        let (begin, rest) = split(&text, 12_000).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "{:?}", started.elapsed());
        assert!(!begin.is_empty() && !rest.is_empty() && begin.len() + rest.len() == text.len());
    }
}
