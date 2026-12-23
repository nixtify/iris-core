//! How many lengths of time a sentence names. "Eine Stunde und 30 Minuten" is one, "10 Minuten Nudeln und 6 Minuten
//! Eier" are two, and adding them up would be a timer nobody asked for.

use crate::lang::LangPack;
use crate::time::duration_at;

/// The separate lengths among `tokens`. Parts belong together when they stand side by side, or with an "and" between
/// them, and the later one is less than one unit of the one before ("1 Stunde 30 Minuten", not "20 Sekunden 10 Sekunden").
pub fn separate(tokens: &[&str], lang: &LangPack) -> usize {
    let (mut count, mut i) = (0, 0);
    // where the last part ended, and its unit in seconds
    let mut last: Option<(usize, i64)> = None;
    while i < tokens.len() {
        let Some((secs, n)) = duration_at(tokens, i, lang) else {
            i += 1;
            continue;
        };
        let goes_on = last.is_some_and(|(end, unit)| {
            let and = LangPack::phrase_at(tokens, end, &lang.time.and_words).unwrap_or(0);
            secs < unit && (end == i || end + and == i)
        });
        if !goes_on {
            count += 1;
        }
        i += n;
        last = Some((i, lang.time.units.seconds(tokens[i - 1]).unwrap_or(secs)));
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(code: &str, text: &str) -> usize {
        let lang = LangPack::builtin().into_iter().find(|l| l.code == code).unwrap();
        separate(&text.split(' ').collect::<Vec<_>>(), &lang)
    }

    #[test]
    fn a_length_of_several_parts_is_one() {
        for text in ["10 minuten", "1 stunde 30 minuten", "eine stunde und 30 minuten", "2 stunden 5 minuten 10 sekunden", "eine halbe stunde", "fünf minuten und 30 sekunden"] {
            assert_eq!(count("de", text), 1, "{text}");
        }
        assert_eq!((count("en", "1 hour and 30 minutes"), count("en", "half an hour"), count("de", "nudeln")), (1, 1, 0));
    }

    #[test]
    fn lengths_apart_from_each_other_are_several() {
        for text in ["erst 10 minuten nudeln dann 5 minuten ziehen lassen", "10 minuten und dann 5 minuten", "10 minuten und 5 minuten", "20 sekunden 10 sekunden", "20 sekunden übung 10 sekunden pause"] {
            assert_eq!(count("de", text), 2, "{text}");
        }
        assert_eq!(count("en", "10 minutes and then 5 minutes and 2 minutes"), 3);
    }
}
