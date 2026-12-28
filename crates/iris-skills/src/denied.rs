//! "Not": sentences that name a thing and a time as a request does, and ask for the opposite. The words are the
//! language's, as expressions of the skill (`[expressions]` in its TOML).

use iris_core::time::{DayRef, scan, TimeExpr, Unclear};
use iris_core::{Cx, Entry, Reply, Utterance};
use serde_json::Value;
use std::ops::Range;

/// The answer to a request that leaves something out ("Lösche alles außer Milch"). What is left out is not understood here:
/// taken as said it would be the only thing named, and the one that is deleted. So nothing changes, and the answer says so.
/// `entries` are those whose title the sentence may say word for word.
pub(crate) fn exception(cx: &Cx, entries: &[Entry]) -> Option<Reply> {
    let titles: Vec<&str> = entries.iter().map(|e| e.title.as_str()).collect();
    cx.lang.dialog.has_exception(&cx.utt.norm, &titles).then(|| unclear(cx, Unclear::Exception))
}

/// The answer when it is not clear on which days something repeats. A guess would ring on the wrong day, so nothing changes.
pub(crate) fn unclear(cx: &Cx, why: Unclear) -> Reply {
    let key = match why {
        Unclear::Exception => "exception",
        Unclear::NothingRepeats => "nothing_repeats",
        Unclear::Rhythm | Unclear::Times => "rhythm",
        Unclear::Day => "day_unknown",
        Unclear::SameTime => "same_time",
    };
    Reply::failed(cx.lang.messages.get(key, &[]))
}

/// "Lösch die Milch um 5": what is done at once is not done when the sentence names a later time for it. `named` marks the
/// words that are names, as a day in them is none ("Lösch Brot für morgen"). The time counts in the part of the sentence
/// that asks or names what is asked about, and in a part that is nothing but it ("…, aber erst um 5"); in any other it
/// only tells why it is for now ("Stopp alle Timer, wir essen um 7").
pub(crate) fn later(cx: &Cx, named: &[bool]) -> bool {
    let (lang, words) = (cx.lang, cx.utt.norms());
    let is = |word: &str, list: &[String]| list.iter().any(|x| x == word);
    let ends = |i: usize| {
        let next = words.get(i + 1).copied().unwrap_or_default();
        cx.utt.tokens[i].sep || cx.utt.tokens[i].stop || is(next, &lang.dialog.joiners) || lang.negation.content.0.is_match(next)
    };
    let clauses = parts(0..words.len(), ends);
    let asking = clauses.iter().position(|clause| lang.negation.request.0.is_match(&words[clause.clone()].join(" ")));
    let today = |day: &DayRef| matches!(day, DayRef::Offset(days) if *days <= 0);
    clauses.iter().enumerate().any(|(n, clause)| {
        let own: Vec<&str> = clause.clone().map(|i| if named.get(i) == Some(&true) { "" } else { words[i] }).collect();
        let found = scan(&own, lang);
        let said = found.expr;
        if said.clock.is_none() && said.relative_secs.is_none() && said.day.as_ref().is_none_or(today) {
            return false;
        }
        let names = || clause.clone().any(|i| named.get(i) == Some(&true)) || cx.expr("subject").is_some_and(|re| re.is_match(&own.join(" ")));
        let filler = |word: &str| [&lang.dialog.time_words, &lang.time.later_tail, &lang.dialog.joiners, &lang.dialog.fillers].into_iter().any(|list| is(word, list));
        asking == Some(n) || names() || own.iter().zip(&found.used).all(|(word, used)| *used || word.is_empty() || filler(word))
    })
}

/// The answer to a time with days left out where nothing repeats: "um 7, sonntags nicht mehr".
pub(crate) fn nothing_repeats(cx: &Cx) -> Option<Reply> {
    let found = scan(&cx.utt.norms(), cx.lang);
    (found.expr.clock.is_some() && found.unclear == Some(Unclear::NothingRepeats)).then(|| unclear(cx, Unclear::NothingRepeats))
}

/// The time in a sentence that asks for `what`, `None` when it asks for something else. What is left of the sentence
/// without the time must be that request, as the skill's expression of that name describes it.
pub(crate) fn about(cx: &Cx, what: &str) -> Option<TimeExpr> {
    let said = cx.rewrite(&cx.utt.norm);
    let words: Vec<&str> = said.split(' ').collect();
    let scan = scan(&words, cx.lang);
    // an offer is for one time: "Ja, um 7 und um 19 Uhr" does not take it
    let one_time = what != "accept" || scan.times.is_empty();
    (one_time && is_about(cx, what, &words, &scan.used)).then_some(scan.expr)
}

/// The same for the `words` without those that are `used`, such as the ones of a duration.
pub(crate) fn is_about(cx: &Cx, what: &str, words: &[&str], used: &[bool]) -> bool {
    let marker = |i: usize| words.get(i).is_some_and(|w| cx.lang.time.clock_markers.iter().any(|m| m == w));
    // "ab morgen", but not "ab um 7": the word in front of a time belongs to it, unless the time has its own
    let of_time = |i: usize| used[i] || (marker(i) && !marker(i + 1) && used.get(i + 1) == Some(&true));
    let rest: Vec<&str> = (0..words.len()).filter(|i| !of_time(*i)).map(|i| words[i]).collect();
    cx.expr(what).is_some_and(|re| re.is_match(&rest.join(" ")))
}

/// "nicht auf 7 sondern auf 8", "nicht heute sondern morgen": when the first time in the sentence, the one `scan` takes, is the one not meant, how many
/// words there are up to the end of "sondern".
pub(crate) fn ruled_out(cx: &Cx) -> Option<usize> {
    let said = cx.expr("not_this_time")?.captures(&cx.utt.norm)?;
    let time = |part: &str| said.name(part).map(|m| scan(&m.as_str().split_whitespace().collect::<Vec<_>>(), cx.lang).expr);
    let (before, ruled_out) = (time("before")?, time("ruled_out")?);
    (before.clock.is_none() && (ruled_out.clock.is_some() || ruled_out.day.is_some())).then(|| said[0].split_whitespace().count())
}

/// What a request does to the thing it names.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Does {
    /// Starts or sets it. Whatever the sentence says is about the thing itself.
    Start,
    /// Makes or changes something with words of its own, in which a "not" may stand ("an Milch nicht vergessen").
    Write,
    /// Deletes something with words of its own.
    Delete,
    /// Ends it, or changes how it runs.
    End,
}

/// The question what is meant, when a "not" may ask for the opposite of the request and no expression of the skill explains
/// it, or when it is not clear what a "no" in it corrects: rather a question too many than something else than was meant.
/// `used`: the words of the time.
pub(crate) fn doubt(cx: &mut Cx, does: Does, used: &[bool]) -> Option<Reply> {
    (cx.utt.correction_unclear || unexplained(cx, does, used)).then(|| ask(cx))
}

/// The question itself.
pub(crate) fn ask(cx: &mut Cx) -> Reply {
    if cx.utt.correction_unclear {
        return ask_correction(cx);
    }
    cx.ask(UNSURE, Value::Null);
    Reply::question(cx.lang.messages.get("negation_unclear", &[]))
}

/// The question what a "no" in the request corrects.
pub(crate) fn ask_correction(cx: &mut Cx) -> Reply {
    cx.ask(UNSURE, Value::Null);
    Reply::question(cx.lang.messages.get("correction_unclear", &[]))
}

/// Where the sentence goes on behind a part that says what not to do: "Lösch die Milch nicht, lösch das Brot" goes on with
/// the bread, and the milk is none of what is asked for. `of_name` as in [`refused`]. `None` when there is no such part.
pub(crate) fn goes_on(cx: &Cx, of_name: &[bool]) -> Option<usize> {
    let not = (0..own_request(cx, cx.utt.len())).rev().find(|&i| cx.lang.negation.word.0.is_match(&cx.utt.tokens[i].norm) && !of_name[i] && !harmless(cx, Does::End, i))?;
    // "Nein, lösch die Milch"
    let only_no = cx.utt.tokens[not].sep && cx.utt.tokens[..=not].iter().all(|t| cx.lang.dialog.is_no(&t.norm));
    (not..cx.utt.len()).find(|&i| cx.utt.tokens[i].sep).map(|i| i + 1).filter(|_| !only_no)
}

/// Whether the answer to a question says no to something: "Nicht auf die Einkaufsliste". `of_name`: the words of a name.
pub(crate) fn denies(cx: &Cx, of_name: &[bool]) -> bool {
    (0..cx.utt.len()).any(|i| cx.lang.negation.word.0.is_match(&cx.utt.tokens[i].norm) && !of_name[i] && !harmless(cx, Does::End, i))
}

/// Whether the "not" at `i` stands in a phrase that denies nothing of such a request.
fn harmless(cx: &Cx, does: Does, i: usize) -> bool {
    let not = &cx.lang.negation;
    let of_kind = if matches!(does, Does::End | Does::Delete) { &not.harmless_ending } else { &not.harmless_making };
    [&not.harmless, of_kind].into_iter().any(|p| p.0.find_iter(&cx.utt.norm).any(|m| cx.utt.token_range(m.range()).contains(&i)))
}

/// Where the last clause in front of `named` begins that is a request of its own ("…, stell einen Timer"), or else 0.
fn own_request(cx: &Cx, named: usize) -> usize {
    let words = cx.utt.norms();
    (0..named).rev().find(|&i| cx.utt.tokens[i].sep).map(|i| i + 1).filter(|&from| cx.lang.negation.request.0.is_match(&words[from..].join(" "))).unwrap_or(0)
}

/// The answer to a request with a "not" about the things it names: "Lösch die Milch nicht" leaves them alone, and where it is
/// not clear what the "not" is about, it is asked. `of_name`: the words of the names.
pub(crate) fn refused(cx: &mut Cx, does: Does, of_name: &[bool]) -> Option<Reply> {
    if !unexplained(cx, does, of_name) {
        return None;
    }
    let rest: String = cx.utt.tokens.iter().zip(of_name).filter(|(_, named)| !**named).map(|(t, _)| format!("{} ", t.norm)).collect();
    if cx.expr("leave").is_some_and(|re| re.is_match(&rest)) {
        return Some(Reply::done(cx.msg("left_alone", &[])));
    }
    doubt(cx, does, of_name)
}

/// Whether the answer to a question about a time names one that is not meant ("Nicht um 7"). `used`: the words of the time.
pub(crate) fn time_denied(cx: &Cx, used: &[bool]) -> bool {
    ruled_out(cx).is_none() && unexplained(cx, Does::Start, used)
}

/// Whether a "not" in `text`, which is to be written down, may be about the request instead ("keine Eier").
pub(crate) fn may_deny(cx: &Cx, text: &str) -> bool {
    let not = &cx.lang.negation;
    let text = text.to_lowercase();
    text.split_whitespace().any(|w| not.word.0.is_match(w)) && !not.harmless.0.is_match(&text)
}

/// How many words a "no" in front of a request takes that answers something else: "Nein, setz Eier auf die Liste".
pub(crate) fn leading_no(cx: &Cx) -> usize {
    let words = cx.utt.norms();
    let n = words.iter().take_while(|w| cx.lang.dialog.is_no(w)).count();
    if cx.lang.negation.request.0.is_match(&words[n..].join(" ")) { n } else { 0 }
}

/// Which words are in a clause that says what is to stay as it is: "Lass die Milch drauf, lösch das Brot".
pub(crate) fn stays(cx: &Cx) -> Vec<bool> {
    let (not, words) = (&cx.lang.negation, cx.utt.norms());
    let requests = |part: &Range<usize>| not.request.0.is_match(&words[part.clone()].join(" "));
    let says = |part: &Range<usize>| not.stays.0.is_match(&words[part.clone()].join(" ")) && !requests(part);
    let mut stays = vec![false; words.len()];
    // up to the next request: "Behalte die Milch, das Brot und die Eier, lösch die Butter"
    let mut goes_on = false;
    for clause in parts(0..words.len(), |i| cx.utt.tokens[i].sep) {
        let joined = parts(clause.clone(), |i| words.get(i + 1).is_some_and(|w| cx.lang.dialog.joiners.iter().any(|j| j == w)));
        // "Die Milch und das Brot bleiben und lösch die Eier": also what stands in front of "bleiben"
        let first_request = joined.iter().position(requests).unwrap_or(joined.len());
        let whole = says(&clause) || joined[..first_request].iter().any(says);
        for (n, part) in joined.iter().enumerate() {
            goes_on = !requests(part) && (goes_on || says(part) || whole && n < first_request);
            stays[part.clone()].fill(goes_on);
        }
    }
    stays
}

/// `range` in parts that end where `ends` says so.
pub(crate) fn parts(range: Range<usize>, ends: impl Fn(usize) -> bool) -> Vec<Range<usize>> {
    let (mut from, mut found) = (range.start, Vec::new());
    for to in range.clone().filter(|&i| ends(i) || i + 1 == range.end).map(|i| i + 1) {
        found.push(from..to);
        from = to;
    }
    found
}

/// Marks in `of_name` where `phrase` stands in the sentence, whatever punctuation it has.
pub(crate) fn mark_phrase(utt: &Utterance, phrase: &str, of_name: &mut [bool]) {
    let words = Utterance::words(phrase);
    let said = utt.norms();
    for at in (0..said.len()).filter(|&at| !words.is_empty() && said[at..].iter().zip(&words).filter(|(a, b)| *a == b).count() == words.len()) {
        of_name[at..at + words.len()].fill(true);
    }
}

/// The intent of the answer to [`doubt`].
pub(crate) const UNSURE: &str = "unsure";

/// The answer: nothing is to be done. `None` for everything else, which is a request of its own.
pub(crate) fn answered(cx: &Cx) -> Option<Reply> {
    let dialog = &cx.lang.dialog;
    (dialog.is_no(&cx.utt.norm) || dialog.is_done(&cx.utt.norm)).then(|| Reply::done(cx.lang.messages.get("cancelled", &[])))
}

/// Which words are in a phrase that denies nothing of a request to end or change something ("noch nicht fertig"), and which in
/// a clause beside the request that has such a phrase and only gives the reason ("…, die Nudeln sind noch nicht fertig").
pub(crate) fn reasons(cx: &Cx) -> (Vec<bool>, Vec<bool>) {
    let (not, words) = (&cx.lang.negation, cx.utt.norms());
    let (mut phrase, mut beside) = (vec![false; words.len()], vec![false; words.len()]);
    let (mut from, mut at) = (0, 0);
    for to in (0..words.len()).filter(|&i| cx.utt.tokens[i].sep || i + 1 == words.len()).map(|i| i + 1) {
        // each clause for itself: a phrase may be one only at the end of it
        let clause = words[from..to].join(" ");
        for found in [&not.harmless, &not.harmless_ending].into_iter().flat_map(|p| p.0.find_iter(&clause)) {
            phrase[cx.utt.token_range(at + found.start()..at + found.end())].fill(true);
        }
        let requests = not.request.0.is_match(&clause) || cx.expr("subject").is_none_or(|re| re.is_match(&clause));
        beside[from..to].fill(!requests && phrase[from..to].contains(&true));
        (from, at) = (to, at + clause.len() + 1);
    }
    (phrase, beside)
}

fn unexplained(cx: &Cx, does: Does, used: &[bool]) -> bool {
    let (not, norm, words) = (&cx.lang.negation, cx.utt.norm.as_str(), cx.utt.norms());
    // without a word for the thing the whole sentence is the request
    let named = cx.expr("subject").and_then(|re| re.find(norm)).map_or(words.len(), |m| cx.utt.token_range(m.range()).start);
    let request = own_request(cx, named);
    let last_of_time = used.iter().rposition(|u| *u).unwrap_or(words.len());
    let denies = |i: usize| {
        if i < named {
            return i >= request;
        }
        let of_content = words[named..i].iter().any(|w| not.content.0.is_match(w));
        let denies_time = || (i + 1..words.len()).find(|&n| used[n] || !not.before_time.0.is_match(words[n])).is_some_and(|n| used[n]);
        !of_content && (i + 1 == words.len() || not.not_wanted.0.is_match(norm) || match does {
            Does::End => true,
            Does::Start => i < last_of_time || not.not_made.0.is_match(norm),
            Does::Write | Does::Delete => denies_time(),
        })
    };
    // "jeden Tag um 7, sonntags nicht": a "not" that the time has understood is explained
    (0..words.len()).any(|i| not.word.0.is_match(words[i]) && !used[i] && !harmless(cx, does, i) && denies(i))
}
