//! Whether the user's own sentence names the action it agrees to. The model says so too, but only the sentence decides:
//! a model that was led astray cannot put words into the user's mouth. The words come from the action's module
//! (`[confirm]` in `modules/<id>/lang/<code>.toml`). One without gets the language's general ones: a host may ask before any
//! action, and there is always a sentence that agrees.

use super::words::words;
use iris_core::modules::{confirm_words, ConfirmWords};
use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

/// Fewer letters say too little about a name of several words ("de", "10").
const TELLING: usize = 3;

/// What stands between two parts of a sentence. Speech recognition often writes none of it: then it is all one part.
const ENDS_A_PART: [char; 10] = [',', '.', ';', ':', '!', '?', '\n', '\u{2013}', '\u{2014}', '\u{2026}'];

/// What a sentence of the user says about one action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Heard {
    /// It holds a word for the action, and the name of everything the action's yes sentence names.
    pub names: bool,
    /// It does so in the action's own words, so it can mean no other question.
    pub this_one: bool,
    /// It holds a word that makes a yes conditional or unsure.
    pub doubtful: bool,
    /// It holds a word that says no, or not this, or not now. What such a sentence means only the model can tell; where a
    /// mistake cannot be taken back, that is not enough.
    pub against: bool,
}

/// The action's own words, or the general ones.
fn confirm(action: &str, lang: &str) -> (&'static ConfirmWords, bool) {
    confirm_words(action, lang).map_or((&words(lang).any, false), |own| (own, true))
}

/// The sentence that agrees to the action with the checked `args`.
pub(crate) fn yes_text(action: &str, args: &Map<String, Value>, lang: &str) -> Option<String> {
    let (confirm, _) = confirm(action, lang);
    let mut text = confirm.yes.clone()?;
    for slot in confirm.slots() {
        // the name goes in as it is, but on one line
        let name = text_of(args, slot).split_whitespace().collect::<Vec<_>>().join(" ");
        text = text.replacen(&format!("{{{slot}}}"), &name, 1);
    }
    Some(text)
}

/// Compares what the user `said` with the action and its checked `args`.
pub(crate) fn heard(action: &str, args: &Map<String, Value>, said: &str, lang: &str) -> Heard {
    let parts: Vec<Vec<String>> = said.split(ENDS_A_PART).map(split).collect();
    let said = parts.concat();
    let mut of_a_name = vec![false; said.len()];
    let (confirm, own) = confirm(action, lang);
    let named = names_every_slot(confirm, args, &said, &mut of_a_name, lang);
    // a word counts once: "Yes, Ringo" names Ringo and says nothing about ringing
    let of_the_action = |word: &String| confirm.words.iter().any(|b| split(b).iter().any(|b| word.starts_with(b.as_str())));
    let language = words(lang);
    let (mut names, mut doubtful, mut against) = (false, false, false);
    let mut of_a_name = of_a_name.into_iter();
    for part in &parts {
        let (names_in, rest): (Vec<_>, Vec<_>) = part.iter().zip(&mut of_a_name).partition(|(_, name)| *name);
        let has = |list: &[String]| list.iter().flat_map(|w| split(w)).any(|w| rest.iter().any(|(word, _)| **word == w));
        let acts = rest.iter().any(|(word, _)| of_the_action(word));
        let reason = !acts && names_in.is_empty() && has(&language.over);
        names |= named && acts;
        doubtful |= has(&language.doubt);
        against |= has(&language.stop) || has(&language.not) && !reason;
    }
    Heard { names, this_one: names && own, doubtful, against }
}

/// Whether the sentence names what `{slot}` stands for, for each slot; marks the words that do.
fn names_every_slot(confirm: &ConfirmWords, args: &Map<String, Value>, said: &[String], of_a_name: &mut [bool], lang: &str) -> bool {
    let slots = confirm.slots();
    if slots.is_empty() {
        return true;
    }
    // the words of the yes sentence itself are no name, so somebody called "Ja" is not named by every yes
    let mut taken = vec![false; said.len()];
    for word in confirm.yes.iter().flat_map(|yes| split(&without_slots(yes))) {
        take(&word, said, &mut taken);
    }
    let small: Vec<String> = words(lang).small.iter().flat_map(|w| split(w)).collect();
    slots.iter().all(|slot| {
        let name = split(text_of(args, slot));
        // a name of nothing but signs cannot be spoken: the word for the action has to do
        if name.is_empty() {
            return true;
        }
        let found: Vec<bool> = name
            .iter()
            .map(|word| {
                let at = take(word, said, &mut taken);
                at.iter().for_each(|i| of_a_name[*i] = true);
                at.is_some()
            })
            .collect();
        let telling: Vec<usize> = (0..name.len()).filter(|i| name[*i].chars().count() >= TELLING && !small.contains(&name[*i])).collect();
        if telling.is_empty() {
            found.iter().all(|f| *f)
        } else {
            telling.iter().any(|i| found[*i])
        }
    })
}

/// Takes the first word of the sentence that is `word` and was not taken yet.
fn take(word: &str, said: &[String], taken: &mut [bool]) -> Option<usize> {
    let at = (0..said.len()).find(|i| !taken[*i] && said[*i] == word)?;
    taken[at] = true;
    Some(at)
}

fn without_slots(yes: &str) -> String {
    yes.split('{').enumerate().map(|(i, piece)| if i == 0 { piece } else { piece.split_once('}').map_or("", |(_, rest)| rest) }).collect::<Vec<_>>().join(" ")
}

fn text_of<'a>(args: &'a Map<String, Value>, name: &str) -> &'a str {
    args.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// The words of a text as they are compared: letters and digits only, without case and accents.
fn split(text: &str) -> Vec<String> {
    let plain: String = text.nfd().filter(|c| !matches!(c, '\u{300}'..='\u{36f}')).flat_map(char::to_uppercase).flat_map(char::to_lowercase).collect();
    plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::confirm::needs_naming;
    use iris_core::actions::registry;
    use serde_json::json;

    fn to(from: &str) -> Map<String, Value> {
        json!({"from": from, "message": "Bin gleich da."}).as_object().unwrap().clone()
    }

    fn reply(from: &str, said: &str) -> bool {
        heard("notification.reply", &to(from), said, "de").names
    }

    #[test]
    fn every_action_that_can_wait_offers_a_yes_that_names_it_and_accepts_it_whatever_the_name() {
        let names = ["Sam", "Jörg Müller-Lüdenscheidt", "Mu\u{308}ller", "Max 🎉", "🎉🎉", "Ja", "Senden", "An", "Falls Wenn", "Nein Nicht", "Stop, But", "Li", "Die", "Dr. O'Neil (Mobil)", "Klasse 10b", "СЕРГЕЙ", "李雷", "Max\nMuster", " ", "{from}"];
        let mut checked = 0;
        // the host may ask before any action, and an imported character needs a yes that names it then too
        for action in registry().all() {
            for lang in ["de", "en"] {
                let own = confirm_words(&action.id, lang).is_some();
                assert!(own || !needs_naming(action.risk), "{} has only the general words in {lang}", action.id);
                for name in names {
                    // every text the action takes is the name
                    let args: Map<String, Value> = action.args.iter().map(|a| (a.name.clone(), json!(name))).collect();
                    let yes = yes_text(&action.id, &args, lang).unwrap_or_else(|| panic!("{}: no yes in [confirm] of lang/{lang}.toml", action.id));
                    assert_eq!(heard(&action.id, &args, &yes, lang), Heard { names: true, this_one: own, doubtful: false, against: false }, "{}, {lang}: {yes:?}", action.id);
                    checked += 1;
                }
            }
        }
        assert!(checked >= 15 * 2 * names.len());
    }

    #[test]
    fn every_action_that_always_asks_has_words_in_every_language() {
        for action in registry().all().iter().filter(|a| a.confirm || a.confirm_after_results) {
            for lang in ["de", "en"] {
                assert!(confirm_words(&action.id, lang).is_some(), "{} in {lang}", action.id);
            }
        }
    }

    #[test]
    fn a_yes_to_send_names_who_gets_it() {
        for said in ["Ja, an Sam senden", "ja schick es an sam", "Genau, antworte Sam das"] {
            assert!(reply("Sam", said), "{said}");
        }
        for said in ["Ja", "Sieht gut aus", "Ja, senden", "Ja, Sam", "Ja, an Anna senden", "Ja, an Samira senden", "Ja, an Sam"] {
            assert!(!reply("Sam", said), "{said}");
        }
        // one telling part of a longer name is enough, a small word of it is not
        assert!(reply("Max Muster", "Ja, an Max senden") && reply("Familie Beispiel", "ja, schick das Familie Beispiel"));
        assert!(!reply("Die Nachbarn", "Ja, die senden") && !reply("Max und Anna", "Ja, und senden"));
        // a name that looks like the words around it
        assert!(!reply("Ja", "Ja, senden") && !reply("Senderella", "Ja, Senderella"));
    }

    #[test]
    fn a_word_for_the_action_is_enough_where_nobody_gets_anything() {
        let delete = |said: &str| heard("reminder.delete", &Map::new(), said, "de").names;
        assert!(delete("Ja, löschen") && delete("JA, LÖSCH SIE") && delete("ja, lo\u{308}schen"));
        assert!(!delete("Ja") && !delete("Sieht gut aus") && !delete("Mach mal"));
        assert!(heard("reminder.delete", &Map::new(), "Yes, delete it", "en").names);
        // a language no module has falls back to English
        assert!(heard("reminder.delete", &Map::new(), "Yes, delete it", "xx").names);
        assert!(!heard("teapot.brew", &Map::new(), "Ja, brühen", "de").names);
    }

    #[test]
    fn a_condition_makes_a_yes_doubtful_unless_it_is_somebodys_name() {
        let doubtful = |from: &str, said: &str| heard("notification.reply", &to(from), said, "de").doubtful;
        assert!(doubtful("Sam", "Ja, an Sam senden, wenn es nicht regnet") && doubtful("Sam", "Vielleicht"));
        assert!(!doubtful("Sam", "Ja, an Sam senden") && !doubtful("Sam", "Ja, die brauche ich nicht mehr"));
        assert!(!doubtful("Falls", "Ja, an Falls senden"));
    }

    #[test]
    fn a_word_that_says_no_speaks_against_it_unless_it_only_gives_the_reason() {
        let against = |action: &str, said: &str, lang: &str| heard(action, &to("Alex"), said, lang).against;
        let (send, delete) = ("notification.reply", "reminder.delete");
        for said in [
            "Nein, nicht an Alex senden", "Stopp, schick das nicht an Alex", "Alex bitte nicht antworten", "Sende das an Anna statt an Alex", "Auf keinen Fall an Alex senden",
            "Warte mit dem Senden an Alex", "Ja, an Alex senden, aber erst morgen", "Okay, dann sende das nicht an Alex", "Sende das ja nicht an Alex", "Alex antworte ich nicht mehr", "Sende das, Alex will ich nicht mehr schreiben",
        ] {
            assert!(against(send, said, "de"), "{said}");
        }
        for said in ["Lösch das bloß nicht", "Genau das nicht löschen", "Ja, lösch es, nein, doch nicht", "Löschen, die brauche ich nicht mehr, halt, warte", "Nicht mehr löschen", "Ja, die lösche ich später", "Ohne zu löschen bitte", "Keinesfalls löschen", "Niemand hat was von löschen gesagt", "Ja, alle löschen außer Oma", "Ja, lösch alle bis auf Oma"] {
            assert!(against(delete, said, "de"), "{said}");
        }
        for said in ["Ja, löschen", "Ja, lösch sie, die brauche ich nicht mehr", "Lösch das. Ich habe keinen Müll mehr!", "Okay, dann lösch sie", "Ja, lösch ne Notiz"] {
            assert!(!against(delete, said, "de"), "{said}");
        }
        for said in ["No, don't delete it", "Don\u{2019}t delete it anymore", "Delete it later", "Yes, delete it, but not now", "Yes, delete all except Grandma"] {
            assert!(against(delete, said, "en"), "{said}");
        }
        // however the speech recognition writes it
        for word in ["can't", "wouldn't", "mustn't", "couldn't", "haven't", "don't"] {
            for word in [word.to_string(), word.replace('\'', "\u{2019}"), word.replace('\'', "")] {
                assert!(against(delete, &format!("You {word} delete that"), "en") && against(send, &format!("I {word} send that to Alex"), "en"), "{word}");
            }
        }
        for said in ["Yes, delete it", "Yes, delete it, I don't need it anymore"] {
            assert!(!against(delete, said, "en"), "{said}");
        }
    }
}
