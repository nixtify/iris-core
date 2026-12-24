//! "Akkustand" is answered with the percent alone; only who asks for the time hears an estimate.

use iris_nlu::slots::battery_time;

#[test]
fn a_question_for_the_time_is_told_from_one_for_the_level() {
    for text in [
        "Wie lange hält der Akku noch?",
        "Wie lang reicht der Akku noch?",
        "Reicht der Akku noch bis heute Abend?",
        "Hält mein Handy noch bis morgen durch?",
        "Wann ist mein Handy voll geladen?",
        "Wann ist der Akku leer?",
        "Was ist die Restlaufzeit vom Akku?",
        "How long will the battery last?",
        "How long until my phone is charged?",
        "Do I have enough battery for tonight?",
        "When will my phone be full?",
        "Will my battery make it to the evening?",
    ] {
        assert!(battery_time(text), "{text}");
    }
    for text in [
        "Akkustand",
        "Wie voll ist der Akku?",
        "Wie viel Akku habe ich noch?",
        "Wie viel Prozent hat mein Handy?",
        "Lädt mein Handy?",
        "Ist der Akku leer?",
        "What is my battery level?",
        "How much battery do I have left?",
        "Is my phone charging?",
        "battery percentage",
    ] {
        assert!(!battery_time(text), "{text}");
    }
}
