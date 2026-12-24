//! "Not": sentences that name a thing and a time as a request does, and ask for the opposite. The words are the
//! language's, as expressions of the skill (`[expressions]` in its TOML).

use iris_core::time::{scan, TimeExpr, Unclear};
use iris_core::{Cx, Entry, Reply};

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
        Unclear::Rhythm => "rhythm",
    };
    Reply::failed(cx.lang.messages.get(key, &[]))
}

/// The time in a sentence that asks for `what`, `None` when it asks for something else. What is left of the sentence
/// without the time must be that request, as the skill's expression of that name describes it.
pub(crate) fn about(cx: &Cx, what: &str) -> Option<TimeExpr> {
    let said = cx.rewrite(&cx.utt.norm);
    let words: Vec<&str> = said.split(' ').collect();
    let scan = scan(&words, cx.lang);
    is_about(cx, what, &words, &scan.used).then_some(scan.expr)
}

/// The same for the `words` without those that are `used`, such as the ones of a duration.
pub(crate) fn is_about(cx: &Cx, what: &str, words: &[&str], used: &[bool]) -> bool {
    let marker = |i: usize| words.get(i).is_some_and(|w| cx.lang.time.clock_markers.iter().any(|m| m == w));
    // "ab morgen", but not "ab um 7": the word in front of a time belongs to it, unless the time has its own
    let of_time = |i: usize| used[i] || (marker(i) && !marker(i + 1) && used.get(i + 1) == Some(&true));
    let rest: Vec<&str> = (0..words.len()).filter(|i| !of_time(*i)).map(|i| words[i]).collect();
    cx.expr(what).is_some_and(|re| re.is_match(&rest.join(" ")))
}

/// "nicht auf 7 sondern auf 8": when the first time in the sentence, the one `scan` takes, is the one not meant, how many
/// words there are up to the end of "sondern".
pub(crate) fn ruled_out(cx: &Cx) -> Option<usize> {
    let said = cx.expr("not_this_time")?.captures(&cx.utt.norm)?;
    let has_time = |part: &str| said.name(part).is_some_and(|m| scan(&m.as_str().split_whitespace().collect::<Vec<_>>(), cx.lang).expr.clock.is_some());
    (!has_time("before") && has_time("ruled_out")).then(|| said[0].split_whitespace().count())
}
