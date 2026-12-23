//! Reading page by page.

use super::*;

/// Reads back to the beginning, as pulling down in the chat does.
fn all(f: &Fixture, scope: Scope, hidden: bool, count: usize) -> Vec<Message> {
    let (mut before, mut messages) = (None, Vec::new());
    loop {
        let page = f.read(|r| r.page(scope, hidden, before, count)).unwrap();
        assert!(page.messages.len() <= count && (page.earlier.is_none() || page.messages.len() == count));
        messages.splice(0..0, page.messages);
        before = page.earlier;
        if before.is_none() {
            return messages;
        }
    }
}

#[test]
fn ten_thousand_messages_without_a_gap() {
    let f = fixture();
    let topics = [f.new_topic(), f.new_topic()];
    let mut conversations = Vec::new();
    f.write(|w| {
        for c in 0..100 {
            let id = w.begin()?.id;
            w.file(&id, [Some(topics[0].as_str()), Some(&topics[1]), None][c % 3])?;
            for n in 0..100 {
                let content = Content::person(format!("Nachricht {}", c * 100 + n));
                w.add(&id, &Content { shown: n % 10 != 0, ..content })?;
            }
            conversations.push(id);
        }
        Ok(())
    })
    .unwrap();
    let numbers = |messages: Vec<Message>| -> Vec<usize> { messages.iter().map(|m| m.content.text["Nachricht ".len()..].parse().unwrap()).collect() };
    let expect = |hidden: bool, of: &dyn Fn(usize) -> bool| -> Vec<usize> { (0..10_000).filter(|n| (hidden || n % 10 != 0) && of(n / 100)).collect() };
    for count in [30, 9_000, 9_999, 10_000, 10_001] {
        assert_eq!(numbers(all(&f, Scope::Everything, true, count)), expect(true, &|_| true));
    }
    assert_eq!(numbers(all(&f, Scope::Everything, false, 30)), expect(false, &|_| true));
    assert_eq!(numbers(all(&f, Scope::Topic(&topics[1]), true, 30)), expect(true, &|c| c % 3 == 1));
    assert_eq!(numbers(all(&f, Scope::Topic(&topics[0]), false, 31)), expect(false, &|c| c % 3 == 0));
    assert_eq!(numbers(all(&f, Scope::Conversation(&conversations[7]), false, 9)), expect(false, &|c| c == 7));
    assert!(all(&f, Scope::Topic("weg"), true, 30).is_empty());
    assert_eq!(f.found("Nachricht 4711"), [4712]);
}

/// The next page follows on, whatever came, went or was moved since the one before.
#[test]
fn a_page_does_not_shift() {
    let f = fixture();
    let id = f.begin();
    let said: Vec<Message> = (0..12).map(|n| f.say(&id, &n.to_string())).collect();
    let page = |before, count| f.read(|r| r.page(Scope::Everything, false, before, count)).unwrap();
    let texts = |page: &Page| page.messages.iter().map(|m| m.content.text.clone()).collect::<Vec<_>>();
    let last = page(None, 4);
    assert_eq!(texts(&last), ["8", "9", "10", "11"]);
    f.say(&id, "neu");
    // the one the page ended at, and one on the next page
    f.write(|w| {
        w.forget_message(&said[8].id)?;
        w.forget_message(&said[6].id)
    })
    .unwrap();
    let next = page(last.earlier, 4);
    assert_eq!(texts(&next), ["3", "4", "5", "7"]);
    assert_eq!(texts(&page(next.earlier, 4)), ["0", "1", "2"]);
}

#[test]
fn a_page_says_when_that_is_all() {
    let f = fixture();
    let page = |before, count| f.read(|r| r.page(Scope::Everything, false, before, count)).unwrap();
    assert_eq!(page(None, 5), Page { messages: Vec::new(), earlier: None });
    let id = f.begin();
    for n in 0..5 {
        f.say(&id, &n.to_string());
    }
    assert_eq!(page(None, 5).earlier, None);
    let first = page(None, 4).earlier;
    assert_eq!((page(first, 4).messages.len(), page(first, 4).earlier), (1, None));
    // nothing asked for: the place stays
    assert_eq!((page(None, 0).messages.len(), page(first, 0).earlier), (0, first));
    assert_eq!(page(page(None, 0).earlier, 9).messages.len(), 5);
}

/// A place is never given twice, so a page that was read before a deletion cannot hide what came after it.
#[test]
fn a_new_message_never_takes_an_old_place() {
    let f = fixture();
    let id = f.begin();
    f.say(&id, "eins");
    let two = f.say(&id, "zwei");
    f.write(|w| w.forget_message(&two.id)).unwrap();
    assert!(f.say(&id, "drei").place > two.place);
    f.write(|w| w.forget_everything()).unwrap();
    let id = f.begin();
    assert!(f.say(&id, "vier").place > two.place + 1);
}
