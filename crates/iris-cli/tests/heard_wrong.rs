//! The network names what a sentence is about, not whether it asks for that: "Die Milch ist leer" sounds like ticking it
//! off, "Ich muss um 5 zum Arzt" like an alarm. What the patterns alone decide stands in specs/not-a-request.spec.

use iris_cli::lists::Placed;
use iris_cli::Session;
use iris_core::{Classifier, Prediction, Reply, ReplyKind};

struct Says(&'static str);

impl Classifier for Says {
    fn classify(&self, _text: &str, _lang: &str) -> Vec<Prediction> {
        vec![Prediction { label: self.0.to_string(), p: 0.99 }]
    }
}

fn session(lang: &str) -> Session {
    // Tuesday, 10 November 2026, 16:00 in Berlin
    Session::new(1_794_322_800_000, "Europe/Berlin", lang)
}

/// What is left open of "Milch" after `text`, and the answer, when the network takes the text for `label`.
fn after(lang: &str, label: &'static str, text: &str) -> (bool, Reply) {
    let mut s = session(lang);
    s.say(if lang == "de" { "Setz Milch auf die Einkaufsliste" } else { "Put milk on the shopping list" });
    s.engine.set_classifier(Box::new(Says(label)));
    let reply = s.say(text);
    let open = |p: &Placed| p.line.item.completed_at.is_none() && ["Milch", "Milk"].contains(&p.line.item.content.title.as_str());
    (iris_cli::lists::all(&s.workspace).iter().any(open), reply)
}

#[test]
fn what_is_not_done_stays_open() {
    let sentences = [
        ("de", "Die Milch ist leer"),
        ("de", "Die Milch ist alle"),
        ("de", "Hab ich vergessen, die Milch"),
        ("de", "Milch nicht vergessen"),
        ("de", "Ich hab die Milch vergessen"),
        ("de", "Kauf Milch"),
        ("de", "Wir brauchen Milch"),
        ("de", "Ich mag Milch"),
        ("de", "Die Milch ist sauer"),
        ("en", "We are out of milk"),
        ("en", "The milk is empty"),
        ("en", "I forgot the milk"),
        ("en", "Get milk"),
        ("en", "Buy milk"),
    ];
    for (lang, text) in sentences {
        let (open, reply) = after(lang, "list_check", text);
        assert!(open, "{text}: {}", reply.text);
        let still = if lang == "de" { "Milch steht noch auf der Liste Einkauf." } else { "Milk is still on the Shopping list." };
        assert_eq!(reply.text, still, "{text}");
    }
}

#[test]
fn a_question_whether_it_is_done_reads_the_list() {
    let sentences = [
        ("de", "Hab ich Milch gekauft"),
        ("de", "Haben wir die Milch schon besorgt"),
        ("de", "Hast du die Milch abgehakt"),
        ("de", "Hat Anna Milch gekauft"),
        ("de", "Ist Milch erledigt"),
        ("de", "Ist die Milch erledigt"),
        ("de", "Wer hat Milch gekauft"),
        ("de", "Haben wir Milch"),
        ("de", "Hab ich Milch"),
        ("de", "Hab ich die Milch schon"),
        ("de", "Haben wir schon Milch"),
        ("de", "Ist die Milch im Wagen"),
        ("en", "Did I buy milk"),
        ("en", "Have I bought milk"),
        ("en", "Is the milk done"),
        ("en", "Do we have milk"),
        ("en", "Is milk here"),
    ];
    for (lang, text) in sentences {
        let (open, reply) = after(lang, "list_check", text);
        assert!(open, "{text}: {}", reply.text);
        let read = if lang == "de" { "Auf der Liste Einkauf steht: Milch." } else { "On the Shopping list: Milk." };
        assert_eq!(reply.text, read, "{text}");
    }
}

#[test]
fn what_is_done_is_ticked_off() {
    let sentences = [
        ("de", "Hak die Milch ab"),
        ("de", "Milch gekauft"),
        ("de", "Vergiss nicht, die Milch abzuhaken"),
        ("de", "Milch hab ich schon"),
        ("de", "Ich hab die Milch"),
        ("de", "Hab die Milch gekauft"),
        ("de", "Hab Milch"),
        ("de", "Milch ham wir"),
        ("de", "Die Milch haben wir"),
        ("de", "Milch ist da"),
        ("de", "Milch ist im Wagen"),
        ("de", "Anna hat Milch mitgebracht"),
        ("en", "Tick off the milk"),
        ("en", "I bought milk"),
        ("en", "I got the milk"),
        ("en", "I picked up the milk"),
        ("en", "I have the milk"),
        ("en", "Milk is in the cart"),
        ("en", "The milk is done"),
    ];
    for (lang, text) in sentences {
        let (open, reply) = after(lang, "list_check", text);
        assert!(!open, "{text}: {}", reply.text);
    }
}

#[test]
fn an_appointment_or_a_question_is_asked_about_first() {
    // where the sentence leaves the day open, the question is about the date; either way nothing is set unasked
    let sentences = [
        ("de", "Ich muss um 5 zum Arzt", true),
        ("de", "Brauche ich morgen um 7 einen Schirm", true),
        ("de", "Um 8 ist das Meeting", true),
        ("de", "Der Zug fährt um 7", false),
        ("en", "Meeting tomorrow at 9", true),
        ("en", "The train leaves at 7", false),
        ("en", "Call mom at 5", false),
    ];
    for (lang, text, yes_sets) in sentences {
        for yes in [true, false] {
            let mut s = session(lang);
            s.engine.set_classifier(Box::new(Says("alarm_set")));
            let asked = s.say(text);
            assert_eq!(asked.kind, ReplyKind::Question, "{text}: {}", asked.text);
            assert!(s.host.0.lock().unwrap().alarms.is_empty(), "{text}");
            let answer = match (lang, yes) {
                ("de", true) => "Ja",
                ("de", false) => "Nein",
                (_, true) => "Yes",
                (_, false) => "No",
            };
            let reply = s.say(answer);
            assert_eq!(s.host.0.lock().unwrap().alarms.len(), usize::from(yes && yes_sets), "{text}, {answer}: {}", reply.text);
        }
    }
}

#[test]
fn getting_up_is_an_alarm() {
    for (lang, text) in [("de", "Ich muss morgen um 7 aufstehen"), ("de", "Ich stehe morgen um 7 auf"), ("de", "Ich muss um 6 raus"), ("de", "Um 7 will ich wach sein"), ("de", "Morgen früh um 7"), ("en", "I have to get up at 7"), ("en", "I need to be up by 7"), ("en", "Get me up at 7"), ("en", "Tomorrow morning at 7")] {
        let mut s = session(lang);
        s.engine.set_classifier(Box::new(Says("alarm_set")));
        let reply = s.say(text);
        assert_eq!(reply.kind, ReplyKind::Done, "{text}: {}", reply.text);
        assert_eq!(s.host.0.lock().unwrap().alarms.len(), 1, "{text}");
    }
}
