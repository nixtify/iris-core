//! "Wann?", "Ruf Oma an": with a question open, a request the core has no pattern for must not be taken for the answer. Only
//! the trained network knows it as one, so this runs with the model in `models/brain`.

use iris_brain::Brain;
use iris_cli::Session;
use iris_core::ReplyKind;
use std::path::Path;

const NOW: i64 = 1_794_322_800_000; // 2026-11-10 16:00 Europe/Berlin

/// The request that makes Iris ask, answers to it, and requests of their own.
struct Case(&'static str, &'static str, &'static [&'static str], &'static [&'static str]);

const TIMES: &[&str] = &[
    "Morgen um 9", "Nein, um 8", "In 20 Minuten", "Heute Abend", "Am besten morgen früh", "Wenn ich nach Hause komme, so um 6", "Mach mal acht Uhr",
    "Ist egal, morgen", "Wie immer um 7", "Morgen um 9 passt gut", "Um 9, da rufe ich sie immer an", "Freitag um 10 zum Geburtstag", "Stell es auf 7 Uhr",
    "Geht auch morgen?", "Kannst du 9 Uhr machen", "Hauptsache vor 10", "Wie ist es mit morgen?",
    // a time and nothing else to do, whatever the network takes it for
    "Ich würde sagen um 9", "Sag um 9 Bescheid", "Wie wäre morgen um 9?", "Wie wär’s mit 9 Uhr?", "Was ist mit 9 Uhr?", "Warum nicht morgen um 9?", "Wäre morgen um 9 okay?",
    "Ich glaube um 9", "Ich meine um 9", "Trag morgen um 9 ein", "Mach morgen um 9 draus", "Verschieb sie auf morgen um 9", "Lass mich um 9 dran denken", "Nächste Woche Montag", "Neujahr um 10",
];
const REQUESTS: &[&str] = &[
    "Wie wird das Wetter morgen um 8?", "Wie voll ist der Akku?", "Ruf Oma an", "Ruf morgen Oma an", "Nein, ruf Oma an", "Regnet es morgen?", "Brauche ich morgen einen Regenschirm?",
    "Habe ich morgen frei?", "Öffne die Kamera", "Trag morgen um 9 Zahnarzt ein", "In welchem Raum habe ich um 10 Mathe?", "Sag mir, wie das Wetter morgen wird", "Wer ist der Bundeskanzler?",
    "Wie ist morgen das Wetter?", "Was ist morgen?", "Habe ich morgen um 9 Zeit?", "Ruf um 9 Ben an",
];

const CASES: &[Case] = &[
    Case("de", "Erinnere mich an Oma", TIMES, REQUESTS),
    Case("de", "Stell einen Wecker", TIMES, REQUESTS),
    Case("de", "Weck mich an Heiligabend um 7", &["Morgen", "Am 24.12. um 8", "Nein, um 8"], REQUESTS),
    Case("de", "Verschiebe die Erinnerung Zahnarzt", TIMES, REQUESTS),
    Case("de", "Stell einen Timer", &["Telefonat 20 Minuten", "Film schauen, zwei Stunden", "Wie wär's mit 10 Minuten?", "Gib mir 10", "Fünf Minuten", "Nimm mal 3 Minuten", "Nudeln, 8 Minuten", "Zwanzig Minuten für das Training", "Bis 18 Uhr", "Mach 5 draus"], &["Wie wird das Wetter in 3 Stunden?", "Regnet es in einer Stunde?", "Ruf Oma an", "Mach 10 Minuten Musik an", "Regnet es in 20 Minuten?"]),
    // whatever is said can be the title, unless it is a question the network knows for certain
    Case("de", "Erstelle eine Erinnerung für morgen um 9", &["Oma anrufen", "Ruf Oma an", "Musik üben", "Regenschirm mitnehmen", "Was schenke ich Ben", "Wie geht es Oma?", "Akkus?"], &["Wie voll ist der Akku?", "Regnet es morgen?", "Welche Termine habe ich morgen?"]),
    // a question on a note is a note
    Case("de", "Neue Notiz", &["Wie war der Test?", "Wann ist Elternabend?", "Wohin mit dem Müll?"], &[]),
    Case("en", "Remind me to call Ben", &["Tomorrow at 9", "No, at 8", "When I get home, about 6", "How about 9", "I'd say 9", "Can you do 9?", "Tomorrow after school at 3", "Right after school at 3", "Does 9 work?", "Exactly 9", "Put it down for 9"], &["Put the dentist down for tomorrow at 9", "Do I have school tomorrow?", "Will it rain tomorrow?", "What about the weather tomorrow?", "Call Anna", "How full is the battery?", "Do I need an umbrella tomorrow?"]),
];

#[test]
fn a_request_ends_the_question_and_an_answer_does_not() {
    let mut session = Session::new(NOW, "Europe/Berlin", "de");
    session.engine.set_classifier(Box::new(Brain::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/brain"))).unwrap()));
    let mut wrong = Vec::new();
    for Case(lang, request, answers, others) in CASES {
        for (said, is_answer) in answers.iter().map(|a| (a, true)).chain(others.iter().map(|o| (o, false))) {
            session.engine.cancel_question();
            session.store.all(None).iter().for_each(|e| assert!(session.store.delete(&e.id)));
            let dentist = request.contains("Zahnarzt");
            if dentist {
                session.engine.process("Erinnere mich morgen um 15 Uhr an den Zahnarzt", lang);
            }
            let question = session.engine.process(request, lang);
            assert_eq!(question.kind, ReplyKind::Question, "{request}: {}", question.text);
            let reply = session.engine.process(said, lang);
            // the skill that asked has the answer; what no skill knows is for the app, and nothing is left behind
            let taken = reply.skill == question.skill;
            let dropped = reply.kind == ReplyKind::Unhandled && !session.engine.has_question() && session.store.all(None).len() == usize::from(dentist);
            // an answer moves the reminder that is there and makes no second one
            let taken = taken && (!dentist || session.store.all(None).len() == 1);
            if (is_answer && !taken) || (!is_answer && !dropped) {
                wrong.push(format!("{request} / {said}: {}/{} {}", reply.skill, reply.intent, reply.text));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
