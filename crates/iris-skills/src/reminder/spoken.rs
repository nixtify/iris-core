//! Which reminder a sentence means that deletes one, and whether it says so beyond doubt. Without a model nobody else
//! would notice the wrong one, so what does not fit counts here, unlike in [`crate::named`].

use iris_core::time::scan;
use iris_core::{Cx, Entry};

/// What the sentence names among the reminders.
pub(super) enum Spoken {
    /// This one: every word that could be a name stands in its title.
    Certain(Entry),
    /// Most likely this one, but something that was said is not in its title, or only the beginning of a word is.
    Perhaps(Entry),
    /// None, or several as well as each other.
    Unclear,
}

/// A word of the sentence.
struct Word {
    text: String,
    /// It belongs to the request ("lösche", "die", "Erinnerung") and not to a name. Words of the language file.
    command: bool,
    /// It says which one by its place in the list ("die erste", "2"). Alone that names none: "Erste Hilfe" is not "the first".
    order: bool,
    /// It belongs to a time.
    time: bool,
}

/// How well a title fits, the most important first: words of the sentence that stand in it, words that begin one of its
/// words, its length when it was said as a whole, and whether it is written as it was said ("Müll" before "Müll!").
type Fit = (usize, usize, usize, bool);

/// The reminder among `items` that the sentence fits best.
pub(super) fn find(cx: &Cx, items: &[Entry]) -> Spoken {
    let said = said(cx);
    let fits: Vec<(Fit, &Entry)> = items.iter().map(|e| (fit(&said, &cx.utt.norm, &e.title), e)).collect();
    let Some(best) = fits.iter().map(|(fit, _)| *fit).max().filter(|fit| *fit != Fit::default()) else { return Spoken::Unclear };
    let mut top = fits.iter().filter(|(fit, _)| *fit == best).map(|(_, e)| *e);
    let (Some(entry), None) = (top.next(), top.next()) else { return Spoken::Unclear };
    let title = words(&entry.title);
    let names = || said.iter().filter(|w| !w.command && !w.time);
    let certain = names().any(|w| !w.order) && names().all(|w| title.contains(&w.text));
    if certain { Spoken::Certain(entry.clone()) } else { Spoken::Perhaps(entry.clone()) }
}

fn fit(said: &[Word], sentence: &str, title: &str) -> Fit {
    let words = words(title);
    let whole = !words.is_empty() && said.windows(words.len()).any(|part| part.iter().map(|w| &w.text).eq(&words));
    let hits = || said.iter().filter(|w| !w.command && words.contains(&w.text));
    let hits = if hits().any(|w| !w.order) { hits().count() } else { 0 };
    // "Zahn" for "Zahnarzt"
    let begins = |w: &Word| w.text.chars().count() >= 4 && !words.contains(&w.text) && words.iter().any(|t| t.starts_with(&w.text));
    let beginnings = said.iter().filter(|w| !w.command && !w.order && !w.time && begins(w)).count();
    (hits, beginnings, if whole { words.len() } else { 0 }, whole && sentence.contains(&title.to_lowercase()))
}

fn said(cx: &Cx) -> Vec<Word> {
    let norms = cx.utt.norms();
    let used = scan(&norms, cx.lang).used;
    let (command, order) = (cx.list("delete_words"), cx.list("order_words"));
    let word = |text: String, time| Word { command: command.contains(&text), order: order.contains(&text) || text.chars().all(char::is_numeric), text, time };
    norms.iter().zip(used).flat_map(|(norm, time)| words(norm).into_iter().map(move |text| (text, time))).map(|(text, time)| word(text, time)).collect()
}

/// The words of a text in lower case: "E-Mail an Chef" is four, "Mathe/Deutsch" two.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}
