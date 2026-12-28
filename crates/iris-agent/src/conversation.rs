//! A conversation out loud, without hands: what the model is told while what it writes is read aloud, whether what the
//! user said is a request at all, and what the model learns about an answer the user did not hear to its end.
//! The words are in `lang/agent/<code>.toml`, `[conversation]` and `[interject]`.

use crate::inbox;
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

const DE: &str = include_str!("../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../lang/agent/en.toml");

/// `[conversation]` of `lang/agent/<code>.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    /// Goes into the system instruction of a turn that is spoken.
    rules: String,
    /// A sentence of nothing but these is a listener's "mhm".
    reactions: Vec<String>,
    /// Stands at the end of an answer the user interrupted.
    cut: String,
}

fn words(lang: &str) -> &'static Words {
    #[derive(Deserialize)]
    struct File {
        conversation: Words,
    }
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| [("de", DE), ("en", EN)].map(|(code, source)| (code, toml::from_str::<File>(source).expect("[conversation] of lang/agent is valid").conversation)).into());
    all.get(lang).unwrap_or_else(|| &all["en"])
}

pub(crate) fn rules(lang: &str) -> &'static str {
    &words(lang).rules
}

/// What a sentence is that the user said while Iris spoke, or right after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// A listener's "mhm" or "okay", or no word at all: nothing to send, and Iris may go on.
    Reaction,
    /// Nothing but words that stop.
    Stop,
    /// It goes to the model, as an interjection or as a request.
    Sentence,
}

/// What `text` is. `asked`: a question or a confirmation waits for the user; then "yes" and "okay" are answers to it
/// and never a reaction.
pub fn heard(text: &str, lang: &str, asked: bool) -> Heard {
    if split(text).is_empty() {
        Heard::Reaction
    } else if made_of(text, &inbox::words(lang).stop) {
        Heard::Stop
    } else if !asked && made_of(text, &words(lang).reactions) {
        Heard::Reaction
    } else {
        Heard::Sentence
    }
}

/// Whether what Iris said holds a question. Anywhere in it, not only at its end: taking an answer for a reaction would
/// leave the question hanging, the other way round only costs a request.
pub fn asks(said: &str) -> bool {
    said.contains(['?', '？', '؟'])
}

/// How far `text` goes, counted in its letters and digits. They are the same in an answer and in what a voice made of it,
/// which may leave out marks, emojis and line breaks.
pub fn length(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphanumeric()).count()
}

/// An answer the user interrupted once they had heard `heard` letters and digits of it ([`length`]), as the model reads
/// it: what was heard, up to the last whole word, and that the rest was not. Unchanged when everything was heard.
pub fn cut_off<'a>(text: &'a str, heard: usize, lang: &str) -> Cow<'a, str> {
    let mut letters = text.char_indices().filter(|(_, c)| c.is_alphanumeric());
    let end = match heard.checked_sub(1) {
        Some(before) => match letters.nth(before) {
            Some((at, last)) if letters.next().is_some() => at + last.len_utf8(),
            _ => return Cow::Borrowed(text),
        },
        None => 0,
    };
    let (mut part, rest) = text.split_at(end);
    if rest.starts_with(char::is_alphanumeric) {
        part = part.trim_end_matches(char::is_alphanumeric);
    } else if end > 0 {
        // the marks that close what was heard: "Sport." and not "Sport"
        let marks = rest.find(|c: char| c.is_alphanumeric() || c.is_whitespace()).unwrap_or(rest.len());
        part = &text[..end + marks];
    }
    let part = part.trim_end();
    let cut = &words(lang).cut;
    Cow::Owned(if part.is_empty() { cut.clone() } else { format!("{part} {cut}") })
}

fn split(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// Whether `text` holds nothing but `phrases`, one or more of them: "Stopp, hör auf", "Ah, okay.".
pub(crate) fn made_of(text: &str, phrases: &[String]) -> bool {
    let said = split(text);
    let mut rest = &said[..];
    while !rest.is_empty() {
        let starts = phrases.iter().map(|phrase| split(phrase)).filter(|phrase| rest.starts_with(phrase));
        let Some(longest) = starts.map(|phrase| phrase.len()).max() else { return false };
        rest = &rest[longest..];
    }
    !said.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listeners_word_is_no_request() {
        for (lang, reactions) in [("de", ["Mhm.", "okay", "Ja, ja.", "Ah, okay.", "Alles klar!", "Ach so, verstehe.", "Mm-hm"]), ("en", ["Mhm.", "Okay.", "Yeah, yeah", "I see.", "Got it!", "Oh, alright", "Uh-huh"])] {
            for text in reactions {
                assert_eq!(heard(text, lang, false), Heard::Reaction, "{lang}: {text}");
            }
        }
        for text in ["", "  ", "…", "?!"] {
            assert_eq!((heard(text, "de", false), heard(text, "de", true)), (Heard::Reaction, Heard::Reaction), "{text:?}");
        }
    }

    #[test]
    fn a_word_more_makes_it_a_sentence() {
        for (lang, sentences) in [("de", ["Nein", "Nein, etwas später.", "Ja, und morgen?", "Okay, trag es ein.", "Danke", "Doch", "Später", "16:30 Uhr", "Jalousie"]), ("en", ["No", "No, a bit later.", "Yes, and tomorrow?", "Okay, add it.", "Thanks", "Really?", "Later", "4:30 pm", "Yesterday"])] {
            for text in sentences {
                assert_eq!(heard(text, lang, false), Heard::Sentence, "{lang}: {text}");
            }
        }
    }

    #[test]
    fn while_something_is_asked_every_word_answers_it() {
        for lang in ["de", "en"] {
            for text in words(lang).reactions.clone() {
                assert_eq!(heard(&text, lang, true), Heard::Sentence, "{lang}: {text}");
            }
        }
        assert_eq!(heard("Ja, okay.", "de", true), Heard::Sentence);
    }

    #[test]
    fn a_stop_is_a_stop_whether_something_is_asked_or_not() {
        for asked in [false, true] {
            assert_eq!(heard("Stopp!", "de", asked), Heard::Stop);
            assert_eq!(heard("Stop it", "en", asked), Heard::Stop);
            assert_eq!(heard("Stopp den Timer", "de", asked), Heard::Sentence);
        }
        // every language names its own, and no word is both
        for lang in ["de", "en"] {
            assert!(words(lang).reactions.iter().all(|r| !made_of(r, &inbox::words(lang).stop)), "{lang}");
        }
    }

    #[test]
    fn a_question_anywhere_in_it_counts() {
        assert!(asks("Soll ich das eintragen? Sag einfach Ja.") && asks("Um wie viel Uhr?"));
        assert!(!asks("Ich habe es eingetragen.") && !asks(""));
    }

    #[test]
    fn an_interrupted_answer_ends_where_the_user_stopped_listening() {
        let text = "Am Montag hast du Sport. Am Dienstag den Zahnarzt.";
        let cut = &words("de").cut;
        let after = |heard: &str| cut_off(text, length(heard), "de").into_owned();
        assert_eq!(after("Am Montag hast du Sport."), format!("Am Montag hast du Sport. {cut}"));
        // not in the middle of a word, however many bytes its letters take
        assert_eq!(after("Am Montag hast du Sport. Am Die"), format!("Am Montag hast du Sport. Am {cut}"));
        assert_eq!(cut_off("Über Öl reden", 6, "de"), format!("Über Öl {cut}"));
        assert_eq!(cut_off("Über Öl reden", 5, "de"), format!("Über {cut}"));
        // nothing heard
        assert_eq!(after(""), *cut);
        assert_eq!(after("A"), *cut);
        // everything heard, with or without its last mark
        for heard in [text, "Am Montag hast du Sport. Am Dienstag den Zahnarzt"] {
            assert_eq!(after(heard), text);
        }
        assert_eq!(cut_off("Ja. \n", 1_000, "en"), "Ja. \n");
        assert_eq!(cut_off("Ja. \n", 2, "en"), "Ja. \n");
    }

    #[test]
    fn what_a_voice_leaves_out_does_not_move_the_cut() {
        let text = "**Montag:** Sport um 16:00 Uhr.\n**Dienstag:** Zahnarzt 🦷 um 9 Uhr.";
        let cut = &words("de").cut;
        assert_eq!(cut_off(text, length("Montag: Sport um 16:00 Uhr. Dienstag:"), "de"), format!("**Montag:** Sport um 16:00 Uhr.\n**Dienstag:** {cut}"));
    }
}
