//! "Akkustand" is answered with the percent alone; who asks for the time hears an estimate too. A missing time is the worse mistake.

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
        "Wie viele Stunden habe ich noch Akku?",
        "Wie viel Zeit bleibt mir mit dem Akku?",
        "Wird der Akku bis heute Abend reichen?",
        "Schafft mein Handy den Tag noch?",
        "Geht mir der Akku vor heute Abend aus?",
        "Um wie viel Uhr ist der Akku leer?",
        "Wie schnell ist mein Handy voll?",
        "Ist der Akku in einer Stunde leer?",
        "Komme ich mit dem Akku noch durch den Tag?",
        "How many hours of battery do I have left?",
        "How much time is left on my battery?",
        "Will my battery die before tonight?",
        "How soon will my phone be charged?",
        "Battery time remaining",
        "Will my phone survive the day?",
        "Is my battery going to run out?",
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
        "Habe ich noch genug Akku?",
        "Ist der Akku fast leer?",
        "Wie voll ist die Batterie?",
        "Hängt das Handy am Strom?",
        "Do I need to charge my phone?",
        "How charged is my phone?",
    ] {
        assert!(!battery_time(text), "{text}");
    }
}
