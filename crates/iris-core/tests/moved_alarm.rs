//! An alarm that goes to another time gets the new one, whatever word says so. The sentences reach the alarm through the
//! trained network, which the specs run without.

use iris_core::lang::LangPack;
use iris_core::time::scan_whole;
use iris_core::Utterance;

fn clock(code: &str, sentence: &str) -> Option<(u8, u8)> {
    let packs = LangPack::builtin();
    let lang = packs.iter().find(|p| p.code == code).expect("language");
    let utt = Utterance::new(sentence, lang);
    let found = scan_whole(&utt.norms(), lang);
    assert!(found.unclear.is_none(), "{sentence}: {:?}", found.unclear);
    found.expr.clock.map(|c| (c.hour, c.minute))
}

#[test]
fn the_new_time_counts() {
    for (code, sentence, hour, minute) in [
        ("de", "Verschiebe den Wecker von 7 auf 8", 8, 0),
        ("de", "Verschiebe den Wecker von 7 Uhr auf 8 Uhr", 8, 0),
        ("de", "Verschieb den Wecker um 7 bitte auf halb neun", 8, 30),
        ("de", "Ändere den Wecker von 7:30 auf 8:15", 8, 15),
        ("de", "Stell den Wecker auf 8", 8, 0),
        ("en", "Move the alarm from 7 to 8", 8, 0),
        ("en", "Move my alarm to 8", 8, 0),
        ("en", "Change my alarm from 7 am to 8 am", 8, 0),
        ("en", "Reschedule my 7 o'clock alarm to 8", 8, 0),
        ("en", "Set my 7 am alarm to 9 pm", 21, 0),
        ("en", "Move the alarm from 7 to 10 to 8", 7, 50),
        ("en", "Move the alarm from ten to seven to eight", 8, 0),
        ("en", "Move the alarm from 10 to 8", 8, 0),
        ("de", "Verschiebe den Wecker von 7 auf zehn vor acht", 7, 50),
    ] {
        assert_eq!(clock(code, sentence), Some((hour, minute)), "{sentence}");
    }
}

#[test]
fn minutes_to_the_hour_are_one_time() {
    for (code, sentence, hour, minute) in [("en", "Wake me at 10 to 8", 7, 50), ("en", "Set an alarm for 5 to 7", 6, 55), ("en", "Set my alarm to ten to eight", 7, 50), ("en", "Set the alarm to 5 to 7", 6, 55), ("en", "Set the alarm to twenty to nine", 8, 40), ("en", "Set an alarm to 10 to 8 tomorrow", 7, 50), ("de", "Weck mich um 5 vor 7", 6, 55)] {
        assert_eq!(clock(code, sentence), Some((hour, minute)), "{sentence}");
    }
}

#[test]
fn a_time_that_is_ruled_out_does_not_count() {
    for (code, sentence, hour, minute) in [("de", "Stell den Wecker auf 7 nicht auf 8", 7, 0), ("de", "Stell den Wecker um 7 nicht auf 8", 7, 0), ("en", "Set the alarm to 7 not to 8", 7, 0)] {
        let packs = LangPack::builtin();
        let lang = packs.iter().find(|p| p.code == code).expect("language");
        let found = scan_whole(&Utterance::new(sentence, lang).norms(), lang);
        assert_eq!(found.expr.clock.map(|c| (c.hour, c.minute)), Some((hour, minute)), "{sentence}");
    }
}

#[test]
fn a_duration_is_no_hour() {
    assert_eq!(clock("de", "Stell den Wecker auf 8 Stunden"), None);
}
