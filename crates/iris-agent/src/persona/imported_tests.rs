use super::imported::{all as loaded, check, get as imported, load};
use super::*;
use serde_json::json;
use std::sync::{Mutex, MutexGuard};

const JUNO: &str = include_str!("../../tests/data/personas/juno.iris-persona.toml");

/// The imported packs belong to the whole process, so the tests that load some take turns and leave none behind.
struct Loading(#[allow(dead_code)] MutexGuard<'static, ()>);

impl Loading {
    fn begin() -> Self {
        static TURN: Mutex<()> = Mutex::new(());
        Self(TURN.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl Drop for Loading {
    fn drop(&mut self) {
        load(&[]);
    }
}

fn named(id: &str) -> String {
    JUNO.replace("id = \"juno\"", &format!("id = \"{id}\""))
}

fn wrong(source: &str) -> Vec<(String, Problem)> {
    places(check(source).expect_err("the file should be refused"))
}

#[test]
fn one_file_holds_a_whole_pack() {
    let juno = check(JUNO).unwrap();
    assert_eq!((juno.id(), juno.name(), juno.address()), ("juno", "Juno", Address::Informal));
    assert_eq!(juno.text("de"), "Du bist Juno, ruhig und genau.\nDu sprichst in kurzen Sätzen.");
    assert_eq!(juno.text("fr"), juno.text("en"));
    assert_eq!((juno.dials().len(), juno.dials()[0].steps()[1].example("en")), (1, Some("Running. Ten minutes.")));
    // a file from Windows, with its line ends and its mark at the beginning, is the same pack
    assert_eq!(check(&format!("\u{feff}{}", JUNO.replace('\n', "\r\n"))), Ok(juno));
}

/// The very check of the shipped packs: a shipped pack written as one file passes, and a mistake is the same one.
#[test]
fn a_shipped_pack_as_one_file_is_the_same_pack() {
    for source in SOURCES {
        let texts: String = source.texts.iter().map(|(code, text)| format!("{code} = '''{text}'''\n")).collect();
        let own = get(source.dir).unwrap();
        let file = format!("{}\n[text]\n{texts}", source.toml).replace(&format!("id = \"{}\"", source.dir), "id = \"copy\"");
        let copy = check(&file).unwrap();
        assert!(copy.imported() && !own.imported());
        assert_eq!((copy.name(), copy.dials(), copy.text("de"), copy.tokens_max("de")), (own.name(), own.dials(), own.text("de"), own.tokens_max("de")));
        assert_eq!(wrong(&file.replace("id = \"copy\"", &format!("id = \"{}\"", source.dir))), one("id", Problem::Taken));
    }
}

#[test]
fn a_file_that_is_too_big_is_not_even_read() {
    let max = config().import.max_bytes;
    let fill = |bytes: usize| format!("{JUNO}#{}", "x".repeat(bytes - JUNO.len() - 1));
    assert!(check(&fill(max)).is_ok());
    assert_eq!(wrong(&fill(max + 1)), one("", Problem::TooBig { bytes: max + 1, max }));
}

/// Hidden characters are found wherever a pack may say something, also when toml writes them as an escape.
#[test]
fn nothing_the_user_cannot_see_gets_in() {
    let hidden = |code: &str| Problem::Hidden { code: code.into() };
    for (from, to, place, code) in [
        ("name = \"Juno\"", "name = \"Ju\u{200b}no\"", "name", "U+200B"),
        ("name = \"Juno\"", "name = \"Ju\\u200Bno\"", "name", "U+200B"),
        ("Du bist Juno", "Du\u{2067} bist Juno", "text/de", "U+2067"),
        ("You are Juno", "You\u{e0061} are Juno", "text/en", "U+E0061"),
        ("\"Tempo\"", "\"Tem\\u202Epo\"", "tempo/label/de", "U+202E"),
        ("Takes her time.", "Takes\u{ad} her time.", "tempo/0/about/en", "U+00AD"),
        ("Läuft.", "\u{3164}Läuft.", "tempo/1/example/de", "U+3164"),
        ("You take your time.", "You\\u0007 take your time.", "tempo/0/text/en", "U+0007"),
    ] {
        assert!(JUNO.contains(from), "{from}");
        assert_eq!(wrong(&JUNO.replacen(from, to, 1)), one(place, hidden(code)));
    }
    // a made-up field or language cannot smuggle one into the list of mistakes either
    let field = wrong(&format!("\"mo\\u202Eod\" = 1\n{JUNO}"));
    assert_eq!(field, one("mood", Problem::Unknown));
    assert_eq!(wrong(&JUNO.replacen("[text]\n", "[text]\n\"x\\u200By\" = \"z\"\n", 1)), one("text/xy", Problem::Unlisted));
}

#[test]
fn mistakes_are_named_together_and_at_most_twenty() {
    let two = JUNO.replace("name = \"Juno\"\n", "").replace("default = 1", "default = 5");
    assert_eq!(wrong(&two), [("name".to_string(), Problem::Missing), ("tempo/default".to_string(), Problem::Range { value: 5, min: 0, max: 1 })]);
    let many: String = (0..50).map(|n| format!("field{n:02} = 1\n")).collect();
    assert_eq!(wrong(&format!("{many}{JUNO}")).len(), config().import.max_faults);
}

/// The app words a mistake itself: it gets the reason with its numbers and the place, not a sentence.
#[test]
fn a_mistake_is_data() {
    let faults = check(&JUNO.replace("Takes her time.", &"a".repeat(101)).replace("address = \"informal\"", "address = \"you\"")).unwrap_err();
    assert_eq!(
        json!(faults),
        json!([{"field": "address", "reason": "address"}, {"dial": 0, "id": "tempo", "step": 0, "field": "about", "lang": "en", "reason": "too_long", "len": 101, "max": 100}])
    );
    assert_eq!(json!(check("id = [").unwrap_err())[0]["line"], 1);
}

/// Files that were damaged at random: refused with a reason or a whole pack, and never a crash.
#[test]
fn a_broken_file_never_stops_the_core() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let odd = ['"', '\'', '[', ']', '{', '}', '=', '\n', '\\', '#', '.', '\u{0}', '\u{202e}', 'ä', '7', '-'];
    let (mut refused, mut passed) = (0, 0);
    for _ in 0..4000 {
        let mut chars: Vec<char> = JUNO.chars().collect();
        for _ in 0..=next(4) {
            let at = next(chars.len());
            match next(4) {
                0 => chars[at] = odd[next(odd.len())],
                1 => chars.insert(at, odd[next(odd.len())]),
                2 => drop(chars.drain(at..(at + next(60)).min(chars.len()))),
                _ => chars.truncate(at.max(1)),
            }
        }
        match check(&chars.into_iter().collect::<String>()) {
            Ok(pack) => {
                passed += 1;
                assert!(pack.languages().chain(["fr"]).all(|l| !pack.text(l).is_empty() && pack.tokens_max(l) <= config().max_tokens));
            }
            Err(faults) => {
                refused += 1;
                assert!((1..=config().import.max_faults).contains(&faults.len()));
            }
        }
    }
    assert!(refused > 1000 && passed > 100, "{refused} refused, {passed} passed");
    for deep in ["[".repeat(60_000), format!("a = {}", "[".repeat(60_000)), format!("a = {}", "{a=".repeat(20_000)), "a.".repeat(30_000)] {
        assert!(check(&deep).is_err());
    }
}

#[test]
fn a_loaded_pack_can_be_chosen_with_its_dials_until_it_is_gone() {
    let _turn = Loading::begin();
    let choice = json!({"id": "juno", "address": "formal", "dials": {"tempo": 0}});
    assert_eq!(json!(Character::chosen(&choice).1), json!([{"what": "persona", "id": "juno"}]));

    assert_eq!(load(&[JUNO.into()]), [Ok("juno".to_string())]);
    let (juno, fell) = Character::chosen(&choice);
    assert_eq!((juno.persona().id(), juno.address(), fell), ("juno", Address::Formal, Vec::new()));
    assert!(juno.text("en").ends_with("\nYou take your time."));
    assert!(all().iter().all(|p| p.id() != "juno"), "it is not one of the shipped packs");

    load(&[]);
    assert_eq!((loaded().len(), imported("juno")), (0, None));
    assert_eq!(Character::chosen(&choice).0, Character::new(standard()));
    assert!(juno.text("en").starts_with("You are Juno"), "a turn that began with it ends with it");
}

#[test]
fn a_broken_pack_leaves_the_others_alone() {
    let _turn = Loading::begin();
    let results = load(&[named("one"), "id = ".into(), named("two"), named("one"), named("iris")]);
    assert_eq!((&results[0], &results[2]), (&Ok("one".to_string()), &Ok("two".to_string())));
    assert!(matches!(&results[1], Err(f) if matches!(f[0].problem, Problem::Syntax { line: 1, .. })));
    assert_eq!(results[3].clone().map_err(places), Err(one("id", Problem::Twice)));
    assert_eq!(results[4].clone().map_err(places), Err(one("id", Problem::Taken)), "a shipped pack is never replaced");
    assert_eq!(loaded().iter().map(|p| p.id().to_string()).collect::<Vec<_>>(), ["one", "two"]);
}

#[test]
fn only_so_many_packs_are_taken() {
    let _turn = Loading::begin();
    let max = config().import.max_packs;
    let results = load(&(0..=max).map(|n| named(&format!("p{n}"))).collect::<Vec<_>>());
    assert!(results[..max].iter().all(Result::is_ok));
    assert_eq!(results[max].clone().map_err(places), Err(one("", Problem::TooMany { max })));
    assert_eq!(loaded().len(), max);
}
