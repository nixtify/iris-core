//! Sentences that name an entry and ask for no change of it: a question whether it is done, a wish for more of it.

use super::names::named_in;
use super::{show, spoken, All};
use crate::denied;
use iris_core::{Cx, Entry, Reply};

/// "Hab ich Milch gekauft", "Did you delete the milk": a question whether something is or was so. What is on the list answers it.
pub(super) fn asks(cx: &Cx) -> bool {
    let says = |name: &str| cx.expr(name).is_some_and(|re| re.is_match(&cx.utt.norm));
    // "Why didn't you delete the milk" wants it done
    says("asks") && !says("bids") && !cx.lang.negation.asks_why.0.is_match(&cx.utt.norm)
}

/// "Lösch die Milch um 5": not now. What was done and when says nothing about that ("…, die hab ich um 5 gekauft").
pub(super) fn later(all: &All, cx: &Cx) -> bool {
    let mut names = super::in_list_phrase(cx);
    let entries = named_in(all, None, &cx.utt.norms());
    entries.iter().for_each(|e| denied::mark_phrase(cx.utt, &e.title, &mut names));
    // "Lösch den Timer morgen" names nothing of the lists: it is for another skill
    (!entries.is_empty() || all.named(cx).is_some()) && !reports(cx) && denied::later(cx, &names)
}

/// "Die Milch hab ich um 5 gekauft" tells what was, "Streich die Milch morgen" asks.
fn reports(cx: &Cx) -> bool {
    cx.expr("is_done").is_some_and(|re| re.is_match(&cx.utt.norm)) && !cx.lang.negation.request.0.is_match(&cx.utt.norm)
}

/// The list such a question is about. `None` when it names neither a list nor an entry: then it is for another skill.
pub(super) fn told(all: &All, cx: &mut Cx) -> Option<Reply> {
    let list = all.named(cx).or_else(|| named_in(all, None, &cx.utt.norms()).first().map(|e| e.collection.clone()))?;
    Some(show(all, cx, Some(list)))
}

/// "Die Milch ist leer", "Kauf Milch", "Ich mag Milch": the network takes any word about an entry for ticking it off. Only
/// what says that it is done does so; for the others the entry is still there.
pub(super) fn open_still(cx: &mut Cx, hits: &[Entry]) -> Option<Reply> {
    // "Die Fertigpizza ist alle": without the name, or a word in it would count
    let mut of_name = vec![false; cx.utt.len()];
    hits.iter().for_each(|e| denied::mark_phrase(cx.utt, &e.title, &mut of_name));
    let around: Vec<&str> = cx.utt.norms().into_iter().zip(of_name).filter_map(|(word, named)| (!named).then_some(word)).collect();
    if cx.expr("is_done").is_none_or(|re| re.is_match(&around.join(" "))) {
        return None;
    }
    let list = hits.first()?.collection.clone();
    let titles: Vec<String> = hits.iter().filter(|e| e.collection == list).map(|e| e.title.clone()).collect();
    cx.remember("list", &list);
    Some(Reply::done(cx.messages.plural("still", titles.len() as i64, &[("items", &spoken(cx, &titles)), ("list", &list)])))
}
