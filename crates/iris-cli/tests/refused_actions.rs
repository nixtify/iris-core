//! "Lösch die Milch nicht" must never delete the milk. Every intent of every skill and every label of the local network
//! stands in one of the tables here: with a request that does something and the same request with a "not", which does
//! nothing, or with the reason why a "not" cannot turn it round. A new one that stands in none fails the test.

use iris_cli::Session;
use iris_core::{Classifier, Notice, Prediction, ReplyKind};
use std::collections::BTreeSet;

const NOW: i64 = 1_794_322_800_000; // 2026-11-10 16:00 Europe/Berlin

/// Skill and intent, language, what is said before (split at `|`; `!sequence` runs one, `!notices` brings two
/// notifications), the request, and the request with a "not".
const REFUSED: &[(&str, &str, &str, &str, &str)] = &[
    ("lists.put", "de", "", "Setz Eier auf die Einkaufsliste", "Setz Eier nicht auf die Einkaufsliste"),
    ("lists.add.list", "de", "Setz Eier auf die Liste", "Auf die Einkaufsliste", "Nicht auf die Einkaufsliste"),
    ("lists.add.list", "en", "Put eggs on the list", "On the shopping list", "Not on the shopping list"),
    ("lists.put", "en", "", "Add eggs to the shopping list", "Do not add eggs to the shopping list"),
    ("lists.add", "de", "", "Eier auf die Einkaufsliste setzen", "Eier nicht auf die Einkaufsliste setzen"),
    ("lists.add", "en", "", "Please get eggs on the shopping list", "Please put eggs not on the shopping list"),
    ("lists.there", "de", "", "Eier auf der Einkaufsliste", "Eier nicht auf der Einkaufsliste"),
    ("lists.there", "en", "", "Eggs on the shopping list", "Eggs not on the shopping list"),
    ("lists.off", "de", "Setz Milch auf die Einkaufsliste", "Milch von der Einkaufsliste", "Milch nicht von der Einkaufsliste"),
    ("lists.off", "en", "Add milk to the shopping list", "Milk off the shopping list", "Milk not off the shopping list"),
    ("lists.buy", "de", "", "Ich muss Eier kaufen", "Ich muss keine Eier kaufen"),
    ("lists.buy", "en", "", "I need to buy eggs", "I do not need to buy eggs"),
    ("lists.swap", "de", "Setz Milch auf die Einkaufsliste", "Ersetz Milch durch Hafermilch", "Ersetz Milch nicht durch Hafermilch"),
    ("lists.swap", "en", "Add milk to the shopping list", "Swap milk for oat milk", "Don't swap milk for oat milk"),
    ("lists.more", "de", "Setz Milch auf die Einkaufsliste", "Und noch Eier", "Und noch nichts"),
    ("lists.more", "en", "Add milk to the shopping list", "And eggs", "And eggs not on the shopping list"),
    ("lists.remove", "de", "Setz Milch auf die Einkaufsliste", "Lösch die Milch", "Lösch die Milch nicht"),
    ("lists.remove", "en", "Add milk to the shopping list", "Delete the milk", "Don't delete the milk"),
    ("lists.check", "de", "Setz Milch auf die Einkaufsliste", "Hak die Milch ab", "Hak die Milch nicht ab"),
    ("lists.check", "en", "Add milk to the shopping list", "Check off the milk", "Don't check off the milk"),
    ("lists.check_all", "de", "Setz Milch auf die Einkaufsliste", "Hak die Einkaufsliste ab", "Hak die Einkaufsliste nicht ab"),
    ("lists.check_all", "en", "Add milk to the shopping list", "Tick everything off", "Don't tick everything off"),
    ("lists.clear", "de", "Setz Milch auf die Einkaufsliste", "Leer die Einkaufsliste", "Leer die Einkaufsliste nicht"),
    ("lists.clear", "en", "Add milk to the shopping list", "Clear the shopping list", "Don't clear the shopping list"),
    ("lists.remove.which", "de", "Setz Hafermilch und Buttermilch auf die Einkaufsliste|Lösch die Milch", "Buttermilch", "Nicht Buttermilch"),
    ("lists.remove.which", "de", "Setz Hafermilch und Buttermilch auf die Einkaufsliste|Lösch die Milch", "Butter", "Nicht Butter"),
    ("lists.remove.which", "en", "Add oat milk and buttermilk to the shopping list|Delete milk", "Buttermilk", "Not buttermilk"),
    ("lists.clear.which", "de", "Setz Äpfel auf die Obstgartenliste|Setz Kekse auf die Kindergartenliste|Leer die Gartenliste", "Obstgarten", "Nicht Obstgarten"),
    ("lists.clear.which", "en", "Add bread to the hardware list|Add cups to the software list|Clear the ware list", "Hardware", "Not hardware"),
    ("notes.add", "de", "", "Notier das Rezept", "Notier das nicht"),
    ("notes.add", "en", "", "Note that Anna called", "Don't note that Anna called"),
    ("notes.remove", "de", "Notiere Garage", "Lösch die Notiz Garage", "Lösch die Notiz Garage nicht"),
    ("notes.remove", "en", "Note garage", "Delete the note garage", "Don't delete the note garage"),
    ("notes.remove.which", "de", "Notiere Garage innen|Notiere Garage außen|Lösche die Notiz Garage", "Innen", "Nicht innen"),
    ("notes.remove.which", "en", "Note garage inside|Note garage outside|Delete the note garage", "Inside", "Not inside"),
    ("reminder.create", "de", "", "Erinnere mich um 18 Uhr an Oma", "Erinnere mich nicht um 18 Uhr an Oma"),
    ("reminder.create", "en", "", "Remind me at 6 pm to call mom", "Don't remind me at 6 pm to call mom"),
    ("reminder.create.time", "de", "Erinnere mich an Oma", "Um 18 Uhr", "Nicht um 18 Uhr"),
    ("reminder.create.time", "en", "Remind me to call mom", "At 6 pm", "Not at 6 pm"),
    ("reminder.delete", "de", "Erinnere mich um 18 Uhr an Oma", "Lösch die Erinnerung an Oma", "Lösch die Erinnerung an Oma nicht"),
    ("reminder.delete", "en", "Remind me at 6 pm to call mom", "Delete the reminder call mom", "Don't delete the reminder call mom"),
    ("reminder.delete.which", "de", "Erinnere mich um 18 Uhr an Oma|Erinnere mich um 19 Uhr an Opa|Lösche eine Erinnerung", "Oma", "Nicht Oma"),
    ("reminder.move", "de", "Erinnere mich um 18 Uhr an Oma", "Verschieb die Erinnerung auf 19 Uhr", "Verschieb die Erinnerung nicht auf 19 Uhr"),
    ("reminder.move", "en", "Remind me at 6 pm to call mom", "Move the reminder to 7 pm", "Don't move the reminder to 7 pm"),
    ("reminder.move.which", "de", "Erinnere mich um 18 Uhr an Oma|Erinnere mich um 19 Uhr an Opa|Verschiebe die Erinnerung auf 20 Uhr", "Oma", "Nicht Oma"),
    ("reminder.move.time", "de", "Erinnere mich um 18 Uhr an Oma|Verschiebe die Erinnerung an Oma", "Auf 19 Uhr", "Nicht auf 19 Uhr"),
    ("reminder.snooze", "de", "Erinnere mich um 18 Uhr an Oma", "Erinnere mich in 10 Minuten nochmal", "Erinnere mich nicht in 10 Minuten nochmal"),
    ("reminder.snooze", "en", "Remind me at 6 pm to call mom", "Remind me again in 10 minutes", "Don't remind me again in 10 minutes"),
    ("alarm.set", "de", "", "Weck mich um 7", "Weck mich nicht um 7"),
    ("alarm.set", "en", "", "Wake me at 7", "Don't wake me at 7"),
    ("alarm.set.time", "de", "Weck mich", "Um 7", "Nicht um 7"),
    ("alarm.set.time", "en", "Wake me", "At 7", "Not at 7"),
    ("alarm.dismiss", "de", "Weck mich um 7", "Schalte den Wecker aus", "Schalte den Wecker nicht aus"),
    ("alarm.dismiss", "en", "Wake me at 7", "Turn off the alarm", "Don't turn off the alarm"),
    ("alarm.off", "de", "Weck mich um 7", "Meinen Wecker ausschalten", "Meinen Wecker nicht ausschalten"),
    ("alarm.delete", "de", "Weck mich um 7", "Lösche den Wecker um 7", "Lösche den Wecker um 7 nicht"),
    ("alarm.delete", "en", "Wake me at 7", "Delete the alarm at 7", "Don't delete the alarm at 7"),
    ("timer.set", "de", "", "Stell einen Timer auf 5 Minuten", "Stell keinen Timer auf 5 Minuten"),
    ("timer.set", "en", "", "Set a timer for 5 minutes", "Don't set a timer for 5 minutes"),
    ("timer.set.duration", "de", "Stell einen Nudeltimer", "5 Minuten", "Nicht 5 Minuten"),
    ("timer.set.duration", "en", "Set a pasta timer", "5 minutes", "Not 5 minutes"),
    ("timer.cancel", "de", "Timer 5 Minuten", "Stopp den Timer", "Stopp den Timer nicht"),
    ("timer.cancel", "en", "Timer 5 minutes", "Cancel the timer", "Don't cancel the timer"),
    ("timer.cancel.which", "de", "Nudeltimer 5 Minuten|Eiertimer 6 Minuten|Stopp den Timer", "Nudeln", "Nicht Nudeln"),
    ("timer.pause", "de", "Timer 5 Minuten", "Pausier den Timer", "Pausier den Timer nicht"),
    ("timer.pause", "en", "Timer 5 minutes", "Pause the timer", "Don't pause the timer"),
    ("timer.resume", "de", "Timer 5 Minuten|Pausier den Timer", "Setz den Timer fort", "Setz den Timer nicht fort"),
    ("timer.resume", "en", "Timer 5 minutes|Pause the timer", "Resume the timer", "Don't resume the timer"),
    ("timer.extend", "de", "Timer 5 Minuten", "Verlänger den Timer um 2 Minuten", "Verlänger den Timer nicht um 2 Minuten"),
    ("timer.extend", "en", "Timer 5 minutes", "Extend the timer by 2 minutes", "Don't extend the timer by 2 minutes"),
    ("timer.restart", "de", "Timer 5 Minuten|Pausier den Timer", "Starte den Timer neu", "Starte den Timer nicht neu"),
    ("timer.restart", "en", "Timer 5 minutes|Pause the timer", "Restart the timer", "Don't restart the timer"),
    ("timer.control.which", "de", "Nudeltimer 5 Minuten|Eiertimer 6 Minuten|Pausier den Timer", "Nudeln", "Nicht Nudeln"),
    ("timer.skip", "de", "!sequence", "Überspring den Schritt", "Überspring den Schritt nicht"),
    ("timer.skip", "en", "!sequence", "Skip this step", "Don't skip this step"),
    ("timer.go_on", "de", "!sequence|Pausier den Timer", "Weiter", "Nicht weiter"),
    ("device.volume", "de", "", "Stell die Lautstärke auf 50 Prozent", "Stell die Lautstärke nicht auf 50 Prozent"),
    ("device.volume", "en", "", "Make it louder", "Don't make it louder"),
    ("device.brightness", "de", "", "Mach den Bildschirm heller", "Mach den Bildschirm nicht heller"),
    ("device.brightness", "en", "", "Set the brightness to 50", "Don't set the brightness to 50"),
    ("device.sound_mode", "de", "", "Stell das Handy auf lautlos", "Stell das Handy nicht auf lautlos"),
    ("device.sound_mode", "en", "", "Put my phone on silent", "Don't put my phone on silent"),
    ("device.dnd", "de", "", "Schalte nicht stören ein", "Schalte nicht stören nicht ein"),
    ("device.dnd", "en", "", "Turn on do not disturb", "Don't turn on do not disturb"),
    ("device.web_search", "de", "", "Such im Internet nach Katzen", "Such im Internet nicht nach Katzen"),
    ("device.web_search", "en", "", "Search the web for cats", "Don't search the web for cats"),
    ("device.reply", "de", "!notices", "Antworte Anna mit bin gleich da", "Antworte Anna nicht mit bin gleich da"),
    ("device.reply", "en", "!notices", "Reply to Anna with on my way", "Don't reply to Anna with on my way"),
    ("device.reply.pick", "de", "!notices|Antworte Chat mit bin gleich da", "Die 1", "Nicht die 1"),
    ("stopwatch.start", "de", "", "Starte die Stoppuhr", "Starte die Stoppuhr nicht"),
    ("stopwatch.start", "en", "", "Start the stopwatch", "Don't start the stopwatch"),
    ("stopwatch.stop", "de", "Starte die Stoppuhr", "Stopp die Stoppuhr", "Stopp die Stoppuhr nicht"),
    ("stopwatch.stop", "en", "Start the stopwatch", "Stop the stopwatch", "Don't stop the stopwatch"),
    ("stopwatch.reset", "de", "Starte die Stoppuhr", "Setz die Stoppuhr zurück", "Setz die Stoppuhr nicht zurück"),
    ("stopwatch.reset", "en", "Start the stopwatch", "Reset the stopwatch", "Don't reset the stopwatch"),
];

/// The other intents: they only tell something, or what is said to them is a yes, a no or words of the user's own.
const TOLD: &[&str] = &[
    "alarm.next", "alarm.list", "clock.time", "clock.date", "convert.convert", "help.examples", "device.playing", "device.notifications", "lists.read", "lists.read_all", "lists.peek", "notes.read", "reminder.list", "reminder.today", "stopwatch.read", "timer.query", "timer.query.named",
    // "läuft weiter": leaves the timers alone; a sequence is not started here; Iris writes no new messages
    "timer.keep", "timer.sequence", "device.send_message",
    // only say that Iris cannot do it that way
    "timer.change", "reminder.move.all",
];
const YES_OR_NO: &[&str] = &["alarm.dismiss.confirm", "alarm.set.confirm", "device.reply.confirm", "lists.add.confirm", "lists.clear.confirm", "lists.remove.confirm", "notes.clear.confirm", "notes.remove.confirm", "reminder.event.confirm", "reminder.create.offered.confirm", "reminder.delete.confirm", "reminder.delete.one.confirm", "timer.one.confirm"];
const OWN_WORDS: &[&str] = &["lists.guided", "lists.add.items", "lists.add.more", "notes.add.text", "reminder.create.title", "timer.set.name"];
/// The question about a "not" itself.
const ABOUT_NOT: &str = "unsure";

/// Labels of the network for what the app does itself, a request and the same with a "not".
const OF_THE_APP: &[(&str, &str, &str, &str)] = &[
    ("call", "de", "Ruf Anna an", "Ruf Anna nicht an"),
    ("call", "de", "Ruf Anna an", "Ruf bitte niemanden an"),
    ("call", "en", "No, call Anna", "No, don't call Anna"),
    ("music_play", "de", "Spiel Kein Schwein ruft mich an", "Spiel keine Musik"),
    ("music_play", "en", "Play Nothing Else Matters", "Don't play music"),
    ("call", "de", "Ruf Anna an, ich habe keine Zeit", "Ruf Anna nicht an, ruf Ben an"),
    ("music_play", "de", "Spiel Musik", "Spiel jetzt keine Musik"),
    ("music_play", "de", "Spiel Musik, mir geht es nicht gut", "Spiel Musik, lieber nicht"),
    ("music_next", "de", "Nächstes Lied, das mag ich nicht", "Nein, nicht das nächste Lied"),
    ("flashlight_off", "de", "Mach die Taschenlampe aus, ich brauche sie nicht mehr", "Mach die Taschenlampe nich aus"),
    ("flashlight_on", "en", "Turn on the flashlight, I can't see anything", "Don't turn on the flashlight, I can see"),
    ("memory_remember", "de", "Merk dir: nicht vor 9 anrufen", "Merk dir das bloß nicht"),
    ("memory_remember", "de", "Merk dir, Fotos soll man nicht speichern", "Merk dir lieber nicht, dass ich Pizza mag"),
    ("search_web", "de", "Such, warum das nicht geht", "Google das nicht"),
    ("search_web", "de", "Such nach Katzen", "Such lieber nicht nach Katzen"),
    ("search_web", "de", "Such Katzen im Internet", "Such Katzen bitte nicht im Internet"),
    ("tasks_create", "de", "Ich muss Eier kaufen und nichts vergessen", "Wir müssen keine Eier kaufen"),
    ("tasks_create", "en", "Create a task to buy eggs", "No need to buy eggs"),
    ("tasks_create", "de", "Füg Blumen nicht gießen zu Tasks hinzu", "Füg Müll rausbringen nicht zu Tasks hinzu"),
    ("calendar_create", "de", "Erstell den Termin Zahnarzt morgen um 8", "Erstell den Termin Zahnarzt morgen um 8 noch nicht"),
    ("music_play", "de", "Kein Problem, spiel Musik", "Spiel gerade nichts"),
    ("music_play", "de", "Warum spielst du keine Musik", "Spiel im Moment keine Musik"),
    ("music_play", "en", "No problem, play some music", "Play nothing right now"),
    ("calendar_create", "de", "Nicht schlecht, trag morgen um 8 Sport ein", "Trag morgen lieber nichts in den Kalender ein"),
    ("calendar_create", "en", "Schedule sports tomorrow", "Put nothing in my calendar tomorrow"),
    ("open_app", "de", "Öffne die Kamera, ich will nichts verpassen", "Öffne gerade keine App"),
    ("open_app", "en", "Open the camera, I don't want to miss anything", "Right now don't open any app"),
    ("search_web", "de", "Keine Ahnung, such nach Katzen", "Such gerade nichts im Internet"),
    ("memory_remember", "de", "Kein Ding, merk dir, Anna mag das nicht", "Merk dir im Moment nichts"),
    ("call", "de", "Ruf Anna an, wenn es nicht stört", "Ruf heute Abend niemanden an"),
    ("call", "en", "No worries, call Anna", "At the moment don't call Anna"),
    ("flashlight_on", "de", "Mach die Taschenlampe an, es ist nicht hell genug", "Mach die Taschenlampe am Montag nicht an"),
    ("flashlight_on", "de", "Warum machst du die Taschenlampe nicht an", "Kein Problem, mach die Taschenlampe nicht an"),
    ("flashlight_on", "en", "Turn on the flashlight, it's not bright enough", "Not bad, but don't turn on the flashlight"),
    ("music_pause", "de", "Musik pausieren", "Musik nicht pausieren"),
    ("music_pause", "en", "Pause the music", "Don't pause the music"),
    ("music_next", "de", "Nächstes Lied", "Nächstes Lied nicht"),
    ("music_next", "en", "Skip this song", "Don't skip this song"),
    ("music_previous", "de", "Spiel das vorherige Lied", "Spiel das vorherige Lied nicht"),
    ("music_previous", "en", "Previous song", "Not the previous song"),
    ("open_app", "de", "Öffne die Karten-App", "Öffne die Karten-App nicht"),
    ("open_app", "en", "Open the maps app", "Don't open the maps app"),
    ("navigation", "de", "Navigiere mich nach Hause", "Navigiere mich nicht nach Hause"),
    ("navigation", "en", "Navigate home", "Don't navigate home"),
    ("flashlight_on", "de", "Mach die Taschenlampe an", "Mach die Taschenlampe nicht an"),
    ("flashlight_on", "en", "Turn on the flashlight", "Don't turn on the flashlight"),
    ("flashlight_off", "de", "Mach die Taschenlampe aus", "Mach die Taschenlampe nicht aus"),
    ("flashlight_off", "en", "Turn off the flashlight", "Don't turn off the flashlight"),
    ("song_recognize", "de", "Erkenne das Lied", "Erkenne das Lied nicht"),
    ("song_recognize", "en", "Recognise this song", "Don't recognise this song"),
    ("system_settings", "de", "Schalte WLAN aus", "Schalte WLAN nicht aus"),
    ("system_settings", "en", "Turn off wifi", "Don't turn off wifi"),
    ("search_web", "de", "Such nach Restaurants die nicht teuer sind", "Such nicht nach Restaurants"),
    ("search_web", "en", "Search for things that are not expensive", "Don't search for restaurants"),
    ("memory_remember", "de", "Merk dir, Anna mag das nicht", "Merk dir das nicht"),
    ("memory_remember", "en", "Remember that I don't eat meat", "Don't remember that"),
    ("tasks_create", "de", "In Tasks eintragen: kein Zucker mehr", "Trag das nicht in Tasks ein: nicht eintragen"),
    ("tasks_create", "en", "Put no more sugar into Tasks", "Don't put that into Tasks"),
    ("calendar_create", "de", "Trag morgen um 8 kein Sport ein", "Trag den Termin morgen nicht ein"),
    ("calendar_create", "en", "Schedule no sugar day tomorrow", "Don't schedule that for tomorrow"),
    ("anime_progress", "de", "Trag Folge 5 als gesehen ein", "Trag Folge 5 nicht als gesehen ein"),
    ("anime_progress", "en", "Mark episode 5 as watched", "Don't mark episode 5 as watched"),
    ("anime_status", "de", "Setz die Serie auf pausiert", "Setz die Serie nicht auf pausiert"),
    ("anime_status", "en", "Put the show on hold", "Don't put the show on hold"),
    ("anime_refresh", "de", "Anime aktualisieren", "Anime nicht aktualisieren"),
    ("anime_refresh", "en", "Refresh my anime", "Don't refresh my anime"),
];

/// Every other label only tells something, or answers a question of the app.
const LABELS_THAT_TELL: &[&str] = &[
    "alarm_list", "alarm_next", "anime_airing", "anime_behind", "anime_changes", "anime_next", "anime_title", "battery", "calculator", "calendar_query", "date", "day_overview", "joke", "list_read", "lyrics", "memory_recall", "note_read", "op_answer", "op_confirm", "op_deny", "op_list", "op_pick", "op_repeat", "op_revise", "op_say_again",
    "school_cancelled", "school_exams", "school_homework", "school_messages", "school_next_lesson", "school_room", "school_timetable", "smalltalk", "smalltalk_compliment", "smalltalk_farewell", "smalltalk_feeling_bad", "smalltalk_feeling_good", "smalltalk_greeting", "smalltalk_help", "smalltalk_howareyou", "smalltalk_identity", "smalltalk_insult", "smalltalk_love", "smalltalk_thanks", "tasks_list", "time", "timer_query", "translate", "weather",
];

struct Says(&'static str);

impl Classifier for Says {
    fn classify(&self, _text: &str, _lang: &str) -> Vec<Prediction> {
        vec![Prediction { label: self.0.to_string(), p: 0.99 }]
    }
}

/// The sentences a skill understands by itself. One that only has tools for the model, such as `tags`, has none.
fn intents(manifest: &toml::Value) -> &[toml::Value] {
    manifest.get("intent").and_then(toml::Value::as_array).map_or(&[], Vec::as_slice)
}

/// Everything a request can have changed, in the store and on the phone.
fn state(s: &Session) -> String {
    let phone = s.host.0.lock().unwrap();
    let mut settings: Vec<_> = phone.settings.iter().collect();
    settings.sort();
    let notes = iris_cli::notes::all(&s.workspace);
    let items: Vec<_> = iris_cli::lists::all(&s.workspace).into_iter().map(|item| (item.list, item.section, item.line)).collect();
    format!("{:?} {notes:?} {items:?} {:?} {:?} {:?} {:?} {settings:?} {}", s.store.all(None), phone.alarms, phone.device, phone.replies, phone.restored, phone.events.len() + phone.tasks.len())
}

fn prepared(lang: &str, before: &str) -> Session {
    let mut s = Session::new(NOW, "Europe/Berlin", lang);
    for said in before.split('|').filter(|said| !said.is_empty()) {
        match said {
            "!sequence" => {
                let args = serde_json::json!({"label": "Tee", "steps": [{"name": "Wasser", "seconds": 60}, {"name": "ziehen", "seconds": 120}]});
                s.engine.execute("timer.sequence", args.as_object().unwrap(), lang, true);
            }
            "!notices" => {
                let notice = |key: &str, title: &str| Notice { key: key.into(), app: "Chat".into(), title: title.into(), text: "Hallo".into(), can_reply: true };
                s.host.0.lock().unwrap().notices.extend([notice("n1", "Anna"), notice("n2", "Ben")]);
            }
            _ => drop(s.say(said)),
        }
    }
    s
}

/// Whether `said`, and a yes to whatever is asked then, changes anything. Time passes, so that a pause shows.
fn changes(lang: &str, before: &str, said: &str) -> (bool, String) {
    let mut s = prepared(lang, before);
    s.host.0.lock().unwrap().now_ms += 5_000;
    let was = state(&s);
    let reply = s.say(said);
    let answer = format!("{}/{} {:?}: {}", reply.skill, reply.intent, reply.kind, reply.text);
    if state(&s) == was {
        s.say(if lang == "de" { "Ja" } else { "Yes" });
    }
    (state(&s) != was, answer)
}

#[test]
fn a_request_with_a_not_changes_nothing() {
    let check = |(intent, lang, before, request, refused): &(&str, &str, &str, &str, &str)| {
        let mut wrong = Vec::new();
        let (does, answer) = changes(lang, before, request);
        // without this the other half would prove nothing
        if !does || !answer.starts_with(&intent.replacen('.', "/", 1)) {
            wrong.push(format!("{intent}: {request:?} does nothing, or is something else: {answer}"));
        }
        let (does, answer) = changes(lang, before, refused);
        if does {
            wrong.push(format!("{intent}: {refused:?} changes something: {answer}"));
        }
        wrong
    };
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let parts: Vec<_> = REFUSED.chunks(REFUSED.len() / 4 + 1).map(|part| scope.spawn(|| part.iter().flat_map(check).collect::<Vec<_>>())).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_intent_of_every_skill_is_in_a_table() {
    let mut declared = BTreeSet::new();
    for dir in std::fs::read_dir("../iris-skills/data").unwrap() {
        let manifest: toml::Value = toml::from_str(&std::fs::read_to_string(dir.unwrap().path().join("skill.toml")).unwrap()).unwrap();
        for intent in intents(&manifest) {
            let id = intent["id"].as_str().unwrap();
            if id != ABOUT_NOT {
                declared.insert(format!("{}.{id}", manifest["id"].as_str().unwrap()));
            }
        }
    }
    let known: BTreeSet<String> = REFUSED.iter().map(|r| r.0).chain(TOLD.iter().chain(YES_OR_NO).chain(OWN_WORDS).copied()).map(str::to_string).collect();
    let missing: Vec<_> = declared.symmetric_difference(&known).collect();
    assert!(missing.is_empty(), "in no table, or in a table and gone: {missing:?}");
}

#[test]
fn what_the_app_would_do_itself_is_refused_before_it_gets_there() {
    let mut wrong = Vec::new();
    for (label, lang, request, refused) in OF_THE_APP {
        let say = |text: &str| {
            let mut s = Session::new(NOW, "Europe/Berlin", lang);
            s.engine.set_classifier(Box::new(Says(label)));
            s.say(text)
        };
        let reply = say(request);
        if reply.kind != ReplyKind::Unhandled {
            wrong.push(format!("{label}: {request:?} does not reach the app: {}", reply.text));
        }
        let reply = say(refused);
        if reply.kind == ReplyKind::Unhandled {
            wrong.push(format!("{label}: {refused:?} reaches the app"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_label_of_the_network_is_in_a_table() {
    let labels = || iris_core::modules::all().iter().flat_map(|m| &m.labels);
    let of_skills: BTreeSet<String> = std::fs::read_dir("../iris-skills/data").unwrap().flat_map(|dir| {
        let manifest: toml::Value = toml::from_str(&std::fs::read_to_string(dir.unwrap().path().join("skill.toml")).unwrap()).unwrap();
        let acts = intents(&manifest).iter().filter_map(|i| i.get("acts")?.as_array().cloned()).flatten();
        acts.map(|a| a.as_str().unwrap().to_string()).collect::<Vec<_>>()
    }).collect();
    let app: BTreeSet<&str> = OF_THE_APP.iter().map(|(label, ..)| *label).collect();
    for (label, about) in labels() {
        let tells = LABELS_THAT_TELL.contains(&label.as_str());
        assert_ne!(about.acts, tells, "{label}: `acts = true` in its module.toml, or a line in LABELS_THAT_TELL");
        assert!(tells || app.contains(label.as_str()) || of_skills.contains(label), "{label} does something and is in no table");
    }
}
