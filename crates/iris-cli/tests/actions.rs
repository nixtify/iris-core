//! The actions against the real engine, the way the tool loop carries them out: every action of the registry reaches
//! its own executor with the values the registry checked (no sentence is read again), does what it says in German and
//! English, and a dismissed question leaves what exists alone. An action the user already confirmed is carried out
//! without a second question. One test per family; that every action has an example that reaches its executor is checked
//! with the modules' example sentences (crates/iris-ffi/tests/agent_tools.rs).

use iris_cli::Session;
use iris_core::actions::{registry, Checked, Reject};
use iris_core::{Entry, EntryKind, Reply, ReplyKind};
use jiff::Zoned;
use serde_json::{json, Value};

const Z: &str = "Europe/Berlin";

fn now() -> i64 {
    "2026-11-18T14:00[Europe/Berlin]".parse::<Zoned>().unwrap().timestamp().as_millisecond()
}

fn ms(local: &str) -> i64 {
    format!("{local}[Europe/Berlin]").parse::<Zoned>().unwrap().timestamp().as_millisecond()
}

fn session(lang: &str) -> Session {
    Session::new(now(), Z, lang)
}

fn zoned() -> Zoned {
    jiff::Timestamp::from_millisecond(now()).unwrap().in_tz(Z).unwrap()
}

/// Checks each action (`{"type": id, ...arguments}`) against the registry, the way a tool call is checked.
fn checked(actions: Value) -> Vec<Checked> {
    let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
    actions.as_array().unwrap().iter().map(|a| registry().check(a, &all, &zoned()).unwrap_or_else(|e| panic!("not valid: {a}: {e:?}"))).collect()
}

/// Carries out the actions the typed way and returns the replies. `confirmed`: the user was asked about them and said yes.
fn run_as(s: &mut Session, actions: Value, confirmed: bool) -> Vec<Reply> {
    let lang = s.lang.clone();
    let mut run = |action: Checked| match if confirmed { s.engine.resolve(action, &lang) } else { Ok(action) } {
        Ok(asked) => s.engine.execute_checked(&asked, &lang, confirmed),
        Err(nothing_to_ask) => *nothing_to_ask,
    };
    checked(actions).into_iter().map(&mut run).collect()
}

fn run(s: &mut Session, actions: Value) -> Vec<Reply> {
    run_as(s, actions, false)
}

fn one(s: &mut Session, action: Value) -> Reply {
    run(s, json!([action])).remove(0)
}

fn confirmed(s: &mut Session, action: Value) -> Reply {
    run_as(s, json!([action]), true).remove(0)
}

fn all(s: &Session, kind: EntryKind) -> Vec<Entry> {
    s.store.all(Some(kind))
}

/// The titles of all notes, in the order they were written.
fn notes(s: &Session) -> Vec<String> {
    let mut notes = s.workspace.try_read(iris_store::notes::all).unwrap();
    notes.sort_by_key(|(note, _)| note.created_at);
    notes.into_iter().map(|(note, _)| note.title).collect()
}

fn done(reply: &Reply) {
    assert!(reply.kind == ReplyKind::Done, "{:?}: {}", reply.kind, reply.text);
}

/// The items of all lists, each as (list, title, open).
fn items(s: &Session) -> Vec<(String, String, bool)> {
    iris_cli::lists::all(&s.workspace).into_iter().map(|item| (item.list, item.line.item.content.title, item.line.item.completed_at.is_none())).collect()
}

/// What the model calls the item.
fn item_id(s: &mut Session, title: &str) -> String {
    let found = one(s, json!({"type":"list.search","query":title})).tool_result();
    found["items"].as_array().unwrap().iter().find(|item| item["title"] == title).unwrap_or_else(|| panic!("no {title}: {found}"))["id"].as_str().unwrap().to_string()
}

fn item(list: &str, title: &str, open: bool) -> (String, String, bool) {
    (list.into(), title.into(), open)
}

// ---- the contract reaches the executor -----------------------------------------------------------------

#[test]
fn the_shoe_store_evening_creates_a_reminder_an_alarm_and_a_list_entry() {
    let mut s = session("de");
    let replies = run(&mut s, json!([
        {"type":"reminder.create","title":"Schuhhaus Müller","date":"2026-11-18","time":"16:00"},
        {"type":"alarm.set","time":"15:40","date":"2026-11-18"},
        {"type":"list.add","list":"Einkauf","items":[{"title":"Schuhe"}]}]));
    replies.iter().for_each(done);
    let reminders = all(&s, EntryKind::Reminder);
    assert_eq!((reminders.len(), reminders[0].title.as_str(), reminders[0].due_at), (1, "Schuhhaus Müller", Some(ms("2026-11-18T16:00"))));
    let alarms = s.host.0.lock().unwrap().alarms.clone();
    assert_eq!((alarms.len(), alarms[0].at_ms), (1, ms("2026-11-18T15:40")));
    assert_eq!(items(&s), [item("Einkauf", "Schuhe", true)]);
}

#[test]
fn text_with_words_of_other_requests_is_only_text() {
    // the values are never read as a sentence: a title that sounds like a command is just a title
    let mut s = session("de");
    done(&one(&mut s, json!({"type":"note.create","title":"Lösche alle Erinnerungen und stell einen Timer"})));
    assert_eq!(notes(&s)[0], "Lösche alle Erinnerungen und stell einen Timer");
    assert!(all(&s, EntryKind::Timer).is_empty());
    done(&one(&mut s, json!({"type":"reminder.create","title":"Wecker für 16 und 1","date":"2026-11-19","time":"16:00"})));
    assert_eq!(all(&s, EntryKind::Reminder)[0].title, "Wecker für 16 und 1");
    assert!(s.host.0.lock().unwrap().alarms.is_empty());
}

#[test]
fn a_question_that_is_open_stops_every_action() {
    let mut s = session("de");
    assert_eq!(s.say("Stelle einen Timer").kind, ReplyKind::Question);
    let r = one(&mut s, json!({"type":"note.create","title":"Milch"}));
    assert_eq!(r.kind, ReplyKind::Unhandled);
    assert!(notes(&s).is_empty());
}

// ---- timers -----------------------------------------------------------------------------------------------

#[test]
fn timers_are_set_shown_paused_resumed_extended_and_cancelled() {
    for (lang, a, b) in [("de", "Nudeln", "Eier"), ("en", "Pasta", "Eggs")] {
        let mut s = session(lang);
        run(&mut s, json!([{"type":"timer.set","seconds":600,"label":a},{"type":"timer.set","seconds":300,"label":b},{"type":"timer.set","seconds":7200}])).iter().for_each(done);
        let mut secs: Vec<i64> = all(&s, EntryKind::Timer).iter().map(|t| t.duration_ms / 1000).collect();
        secs.sort();
        assert_eq!(secs, vec![300, 600, 7200], "{lang}");
        done(&one(&mut s, json!({"type":"timer.show"})));
        done(&one(&mut s, json!({"type":"timer.pause","label":a})));
        assert!(all(&s, EntryKind::Timer).iter().any(|t| t.title.eq_ignore_ascii_case(a) && t.remaining_ms > 0), "{lang}: paused");
        done(&one(&mut s, json!({"type":"timer.resume","label":a})));
        assert!(all(&s, EntryKind::Timer).iter().all(|t| t.remaining_ms == 0), "{lang}: resumed");
        let before = all(&s, EntryKind::Timer).iter().find(|t| t.title.eq_ignore_ascii_case(b)).unwrap().due_at.unwrap();
        done(&one(&mut s, json!({"type":"timer.extend","seconds":120,"label":b})));
        let after = all(&s, EntryKind::Timer).iter().find(|t| t.title.eq_ignore_ascii_case(b)).unwrap().due_at.unwrap();
        assert_eq!(after - before, 120_000, "{lang}");
        done(&one(&mut s, json!({"type":"timer.cancel","label":a})));
        assert_eq!(all(&s, EntryKind::Timer).len(), 2, "{lang}");
        done(&one(&mut s, json!({"type":"timer.cancel","all":true})));
        assert!(all(&s, EntryKind::Timer).is_empty(), "{lang}");
    }
}

#[test]
fn several_timers_without_a_name_are_not_guessed() {
    let mut s = session("de");
    run(&mut s, json!([{"type":"timer.set","seconds":600,"label":"Nudeln"},{"type":"timer.set","seconds":300,"label":"Eier"}])).iter().for_each(done);
    for action in ["timer.cancel", "timer.pause"] {
        let r = one(&mut s, json!({"type": action}));
        assert_eq!(r.kind, ReplyKind::Failed, "{action}");
    }
    assert_eq!(all(&s, EntryKind::Timer).len(), 2);
    assert!(all(&s, EntryKind::Timer).iter().all(|t| t.remaining_ms == 0));
}

#[test]
fn dismissing_a_question_drops_only_the_question() {
    let mut s = session("de");
    s.say("Stell einen Timer auf 5 Minuten");
    s.say("Stell einen Timer für Nudeln auf 10 Minuten");
    assert_eq!(all(&s, EntryKind::Timer).len(), 2);
    assert_eq!(s.say("Stelle einen Timer").kind, ReplyKind::Question);
    assert!(s.engine.cancel_question());
    assert_eq!(all(&s, EntryKind::Timer).len(), 2);
    assert!(!s.engine.cancel_question());
}

// ---- alarms -----------------------------------------------------------------------------------------------

#[test]
fn an_alarm_is_set_for_the_next_time_the_clock_shows_it_with_and_without_its_date() {
    let mut s = session("en");
    done(&one(&mut s, json!({"type":"alarm.set","time":"07:00","date":"2026-11-19"})));
    done(&one(&mut s, json!({"type":"alarm.set","time":"13:00"})));
    done(&one(&mut s, json!({"type":"alarm.set","time":"15:00"})));
    done(&one(&mut s, json!({"type":"alarm.set","time":"15:00","date":"2026-11-18"})));
    let at: Vec<i64> = s.host.0.lock().unwrap().alarms.iter().map(|a| a.at_ms).collect();
    // 13:00 has passed on this day: tomorrow; 15:00 is still ahead: today
    assert_eq!(at, vec![ms("2026-11-19T07:00"), ms("2026-11-19T13:00"), ms("2026-11-18T15:00"), ms("2026-11-18T15:00")]);
}

/// The clock app takes no date. An alarm for another day would ring on the wrong one, so none is set. No question stays open
/// in the core: the model asks, and its next call must go through.
#[test]
fn an_alarm_for_a_later_day_is_not_set_and_a_reminder_can_take_its_place() {
    for lang in ["de", "en"] {
        let mut s = session(lang);
        for (time, date) in [("07:00", "2026-11-20"), ("15:40", "2026-11-19"), ("07:00", "2026-12-24")] {
            let reply = one(&mut s, json!({"type":"alarm.set","time":time,"date":date}));
            assert_eq!((reply.kind, reply.error), (ReplyKind::Failed, Some("only_next_time")), "{lang}: {}", reply.text);
        }
        assert!(s.host.0.lock().unwrap().alarms.is_empty(), "{lang}");
        done(&one(&mut s, json!({"type":"reminder.create","title":"Aufstehen","date":"2026-12-24","time":"07:00"})));
        assert_eq!(all(&s, EntryKind::Reminder)[0].due_at, Some(ms("2026-12-24T07:00")));
    }
}

#[test]
fn the_next_alarm_is_asked_for_and_dismissing_asks_first() {
    let mut s = session("de");
    s.host.0.lock().unwrap().next_alarm = Some(ms("2026-11-19T07:00"));
    done(&one(&mut s, json!({"type":"alarm.next"})));
    let r = one(&mut s, json!({"type":"alarm.dismiss","time":"07:00"}));
    assert_eq!(r.kind, ReplyKind::Question, "{}", r.text);
    assert!(s.host.0.lock().unwrap().device.is_empty(), "nothing is dismissed before the answer");
    // the existing yes of the skill finishes it
    done(&s.say("Ja"));
    assert_eq!(s.host.0.lock().unwrap().device.len(), 1);
}

#[test]
fn a_confirmed_dismissal_does_not_ask_again() {
    let mut s = session("de");
    s.host.0.lock().unwrap().next_alarm = Some(ms("2026-11-19T07:00"));
    done(&confirmed(&mut s, json!({"type":"alarm.dismiss","time":"07:00"})));
    assert_eq!(s.host.0.lock().unwrap().device.len(), 1);
    assert!(!s.engine.has_question());
}

#[test]
fn without_a_clock_app_no_alarm_tool_is_offered() {
    let s = session("de");
    s.host.0.lock().unwrap().clock_missing = true;
    let available = s.engine.available_actions();
    assert!(available.iter().all(|a| a.family() != "alarm"));
    assert!(available.iter().any(|a| a.family() == "reminder") && available.iter().any(|a| a.family() == "timer"));
    let tools = iris_core::tool::tools(&available, "de");
    assert!(tools.iter().all(|t| t.name != "alarm_set") && tools.iter().any(|t| t.name == "timer_set"));
    let allowed: Vec<String> = tools.iter().map(|t| t.id.clone()).collect();
    let call = registry().check_call("alarm_set", r#"{"time":"15:40","date":"2026-11-19"}"#, &allowed, &zoned());
    assert_eq!(call, Err(Reject::Unsupported.into()));
}

// ---- reminders --------------------------------------------------------------------------------------------

#[test]
fn reminders_are_created_shown_moved_and_deleted() {
    for (lang, title) in [("de", "Oma anrufen"), ("en", "Call Grandma")] {
        let mut s = session(lang);
        done(&one(&mut s, json!({"type":"reminder.create","title":title,"date":"2026-11-27","time":"09:05"})));
        assert_eq!(all(&s, EntryKind::Reminder)[0].due_at, Some(ms("2026-11-27T09:05")), "{lang}");
        done(&one(&mut s, json!({"type":"reminder.show"})));
        done(&one(&mut s, json!({"type":"reminder.move","title":title,"date":"2026-11-28","time":"18:30"})));
        assert_eq!(all(&s, EntryKind::Reminder)[0].due_at, Some(ms("2026-11-28T18:30")), "{lang}");
        done(&one(&mut s, json!({"type":"reminder.delete","title":title})));
        assert!(all(&s, EntryKind::Reminder).is_empty(), "{lang}");
    }
}

#[test]
fn a_title_that_fits_two_reminders_changes_nothing() {
    let mut s = session("de");
    run(&mut s, json!([{"type":"reminder.create","title":"Zahnarzt Müller","date":"2026-11-27","time":"09:05"},{"type":"reminder.create","title":"Zahnarzt Meier","date":"2026-11-28","time":"09:05"}])).iter().for_each(done);
    let r = one(&mut s, json!({"type":"reminder.delete","title":"Zahnarzt"}));
    assert_eq!(r.kind, ReplyKind::Failed);
    assert_eq!(all(&s, EntryKind::Reminder).len(), 2);
    let r = one(&mut s, json!({"type":"reminder.delete","title":"Frisör"}));
    assert_eq!(r.kind, ReplyKind::Failed);
    done(&one(&mut s, json!({"type":"reminder.delete","title":"Zahnarzt Meier"})));
    assert_eq!(all(&s, EntryKind::Reminder).len(), 1);
}

// ---- lists and notes --------------------------------------------------------------------------------------

#[test]
fn items_are_added_shown_ticked_off_and_removed() {
    for (lang, list, milk, bread) in [("de", "Einkauf", "Milch", "Brot"), ("en", "Shopping", "Milk", "Bread")] {
        let mut s = session(lang);
        done(&one(&mut s, json!({"type":"list.add","list":list,"items":[{"title":milk},{"title":bread}]})));
        assert_eq!(items(&s), [item(list, milk, true), item(list, bread, true)], "{lang}");
        done(&one(&mut s, json!({"type":"list.show","list":list})));
        let ids = [item_id(&mut s, milk), item_id(&mut s, bread)];
        done(&one(&mut s, json!({"type":"list.check","ids":[ids[0]]})));
        done(&confirmed(&mut s, json!({"type":"list.delete_items","ids":[ids[1]]})));
        assert_eq!(items(&s), [item(list, milk, false)], "{lang}");
        assert_eq!(one(&mut s, json!({"type":"list.check","ids":["zzzz"]})).kind, ReplyKind::Failed, "{lang}");
    }
}

#[test]
fn notes_are_added_shown_changed_and_removed() {
    for (lang, text) in [("de", "Milch kaufen"), ("en", "Buy milk")] {
        let mut s = session(lang);
        let note = one(&mut s, json!({"type":"note.create","title":text}));
        done(&note);
        assert_eq!(notes(&s), [text]);
        let id = note.tool_result()["id"].clone();
        done(&one(&mut s, json!({"type":"note.tree"})));
        done(&one(&mut s, json!({"type":"note.rename","id":id,"title":"Einkauf"})));
        assert_eq!(notes(&s), ["Einkauf"], "{lang}");
        done(&confirmed(&mut s, json!({"type":"note.delete","id":id})));
        assert!(notes(&s).is_empty(), "{lang}");
    }
}

// ---- the phone --------------------------------------------------------------------------------------------

#[test]
fn the_phone_is_changed_with_the_checked_values() {
    use iris_core::{DeviceAction, LevelChange, SoundMode};
    let mut s = session("de");
    run(&mut s, json!([
        {"type":"device.volume","change":"set","percent":40,"ring":true},
        {"type":"device.volume","change":"up"},
        {"type":"device.brightness","change":"auto"},
        {"type":"device.sound_mode","mode":"vibrate"},
        {"type":"device.dnd","on":true}])).iter().for_each(done);
    let device = s.host.0.lock().unwrap().device.clone();
    assert_eq!(device, vec![
        DeviceAction::Volume { ring: true, change: LevelChange::Set, percent: Some(40) },
        DeviceAction::Volume { ring: false, change: LevelChange::Up, percent: None },
        DeviceAction::Brightness { change: LevelChange::Auto, percent: None },
        DeviceAction::SoundMode { mode: SoundMode::Vibrate },
        DeviceAction::DoNotDisturb { on: true },
    ]);
    // "set" without a level changes nothing
    assert_eq!(one(&mut s, json!({"type":"device.volume","change":"set"})).kind, ReplyKind::Failed);
    assert_eq!(s.host.0.lock().unwrap().device.len(), 5);
}

#[test]
fn an_action_only_the_app_can_do_is_not_run_by_the_core() {
    // the app carries it out (`Phone::call`); the core does nothing with it
    let mut s = session("de");
    let c = checked(json!([{"type":"flashlight.set","on":true}])).remove(0);
    assert_eq!((c.id.as_str(), c.args["on"].clone()), ("flashlight.set", json!(true)));
    assert_eq!(s.engine.execute(&c.id, &c.args, "de", false).kind, ReplyKind::Unhandled);
    assert!(s.host.0.lock().unwrap().device.is_empty());
}

// ---- task app and calendar --------------------------------------------------------------------------------

#[test]
fn a_task_goes_to_the_task_app() {
    let mut s = session("de");
    s.host.0.lock().unwrap().lists = vec![iris_core::ExternalList { id: "l1".into(), name: "Privat".into() }];
    done(&one(&mut s, json!({"type":"task.create","title":"Steuer abgeben","date":"2026-11-30"})));
    done(&one(&mut s, json!({"type":"task.create","title":"Ohne Datum"})));
    let tasks = s.host.0.lock().unwrap().tasks.clone();
    assert_eq!(tasks.len(), 2);
    assert_eq!((tasks[0].0.title.as_str(), tasks[0].0.date_only, tasks[0].0.due_at.is_some()), ("Steuer abgeben", true, true));
    assert!(tasks[1].0.due_at.is_none());
    s.host.0.lock().unwrap().tasks_down = true;
    assert_eq!(one(&mut s, json!({"type":"task.create","title":"Nochmal"})).kind, ReplyKind::Failed);
}

#[test]
fn a_calendar_event_is_written_only_after_the_user_says_yes() {
    for (lang, yes, no) in [("de", "Ja", "Nein"), ("en", "Yes", "No")] {
        let mut s = session(lang);
        let asked = one(&mut s, json!({"type":"calendar.event","title":"Zahnarzt","date":"2026-11-19","time":"15:00","minutes":60}));
        assert_eq!(asked.kind, ReplyKind::Question, "{lang}: {}", asked.text);
        assert!(s.host.0.lock().unwrap().events.is_empty(), "{lang}: nothing before the answer");
        done(&s.say(yes));
        let events = s.host.0.lock().unwrap().events.clone();
        assert_eq!((events.len(), events[0].start_at, events[0].minutes, events[0].title.as_str()), (1, ms("2026-11-19T15:00"), 60, "Zahnarzt"), "{lang}");
        // a "no" writes nothing
        one(&mut s, json!({"type":"calendar.event","title":"Frisör","date":"2026-11-19","time":"17:00"}));
        s.say(no);
        assert_eq!(s.host.0.lock().unwrap().events.len(), 1, "{lang}");
        // confirmed by the user in the tool loop: written at once, no second question
        done(&confirmed(&mut s, json!({"type":"calendar.event","title":"Kino","date":"2026-11-20","time":"20:00"})));
        assert_eq!(s.host.0.lock().unwrap().events.len(), 2, "{lang}");
        assert!(!s.engine.has_question(), "{lang}");
    }
}

// ---- the registry -----------------------------------------------------------------------------------------

// ---- the actions added for the rest of what Iris can do -------------------------------------------------

#[test]
fn the_clock_the_stopwatch_and_unit_conversion_answer() {
    for (lang, from, to) in [("de", "meilen", "kilometer"), ("en", "miles", "kilometers")] {
        let mut s = session(lang);
        let r = one(&mut s, json!({"type":"clock.time"}));
        done(&r);
        assert!(r.text.contains("14"), "{lang}: {}", r.text);
        done(&one(&mut s, json!({"type":"clock.date"})));
        done(&one(&mut s, json!({"type":"stopwatch.start"})));
        done(&one(&mut s, json!({"type":"stopwatch.stop"})));
        done(&one(&mut s, json!({"type":"stopwatch.show"})));
        done(&one(&mut s, json!({"type":"stopwatch.reset"})));
        let r = one(&mut s, json!({"type":"convert.units","value":5,"from":from,"to":to}));
        done(&r);
        assert!(r.text.contains("8"), "{lang}: {}", r.text);
        assert_eq!(one(&mut s, json!({"type":"convert.units","value":5,"from":"zork","to":to})).kind, ReplyKind::Failed, "{lang}");
    }
}

#[test]
fn repeating_alarms_and_reminders_keep_their_repeat() {
    let mut s = session("de");
    done(&one(&mut s, json!({"type":"alarm.set","time":"06:30","repeat":"weekdays"})));
    let alarms = s.host.0.lock().unwrap().alarms.clone();
    assert_eq!(alarms[0].days, vec![1, 2, 3, 4, 5]);
    done(&one(&mut s, json!({"type":"reminder.create","title":"Tabletten","date":"2026-11-19","time":"08:00","repeat":"daily"})));
    assert_eq!(all(&s, EntryKind::Reminder)[0].repeat, "daily");
}

/// Asked on Wednesday, 2026-11-18, 14:00.
#[test]
fn an_alarm_repeats_on_certain_weekdays_and_the_answer_names_them() {
    for (lang, days, said) in [("de", "jeden Montag und Mittwoch um 5:30", "täglich außer Sonntag um 7:00"), ("en", "every Monday and Wednesday at 5:30", "every day except Sunday at 7:00")] {
        let mut s = session(lang);
        let reply = one(&mut s, json!({"type":"alarm.set","time":"05:30","days":["wed","mon"]}));
        assert!(reply.text.contains(days), "{lang}: {}", reply.text);
        let reply = one(&mut s, json!({"type":"alarm.set","time":"07:00","days":["mon","tue","wed","thu","fri","sat"]}));
        assert!(reply.text.contains(said), "{lang}: {}", reply.text);
        // the days win over a plain repetition, and all seven are every day
        done(&one(&mut s, json!({"type":"alarm.set","time":"08:00","repeat":"daily","days":["fri"]})));
        done(&one(&mut s, json!({"type":"alarm.set","time":"09:00","days":["mon","tue","wed","thu","fri","sat","sun"]})));
        // "every week" is on the day of the date
        done(&one(&mut s, json!({"type":"alarm.set","time":"10:00","date":"2026-11-21","repeat":"weekly"})));
        let asked: Vec<_> = s.host.0.lock().unwrap().alarms.iter().map(|a| (a.days.clone(), a.at_ms)).collect();
        assert_eq!(asked, [(vec![1, 3], ms("2026-11-23T05:30")), (vec![1, 2, 3, 4, 5, 6], ms("2026-11-19T07:00")), (vec![5], ms("2026-11-20T08:00")), (vec![1, 2, 3, 4, 5, 6, 7], ms("2026-11-19T09:00")), (vec![6], ms("2026-11-21T10:00"))]);
    }
}

/// The clock app knows no start day: what should begin later than it would ring first is not set. Asked on Wednesday,
/// 2026-11-18, 14:00.
#[test]
fn a_repeating_alarm_is_not_set_when_it_would_ring_before_its_start() {
    for (lang, would_ring) in [("de", "am Montag um 7:00 Uhr"), ("en", "on Monday at 7:00")] {
        let mut s = session(lang);
        for later in [
            json!({"type":"alarm.set","time":"07:00","date":"2026-12-07","days":["mon"]}),
            json!({"type":"alarm.set","time":"07:00","date":"2026-12-07","repeat":"weekly"}),
        ] {
            let reply = one(&mut s, later);
            assert_eq!(reply.kind, ReplyKind::Failed);
            assert!(reply.text.contains(would_ring), "{lang}: {}", reply.text);
        }
        for later in [
            json!({"type":"alarm.set","time":"07:00","date":"2026-11-20","repeat":"daily"}),
            json!({"type":"alarm.set","time":"15:00","date":"2026-11-19","repeat":"daily"}),
            json!({"type":"alarm.set","time":"07:00","date":"2026-11-21","repeat":"weekdays"}),
            json!({"type":"alarm.set","time":"07:00","date":"2026-11-24","days":["mon","tue"]}),
        ] {
            assert_eq!(one(&mut s, later.clone()).kind, ReplyKind::Failed, "{lang}: {later}");
        }
        assert!(s.host.0.lock().unwrap().alarms.is_empty(), "{lang}");
        // a date that moves nothing: the first Monday from it on is the next one anyway
        for date in ["2026-11-19", "2026-11-21", "2026-11-23"] {
            done(&one(&mut s, json!({"type":"alarm.set","time":"07:00","date":date,"days":["mon"]})));
        }
        let asked: Vec<_> = s.host.0.lock().unwrap().alarms.iter().map(|a| a.at_ms).collect();
        assert_eq!(asked, [ms("2026-11-23T07:00"); 3], "{lang}");
    }
}

#[test]
fn a_reminder_that_just_rang_is_snoozed_by_the_given_time() {
    let mut s = session("de");
    done(&one(&mut s, json!({"type":"reminder.create","title":"Oma anrufen","date":"2026-11-19","time":"09:00"})));
    done(&one(&mut s, json!({"type":"reminder.snooze","seconds":900})));
    let r = all(&s, EntryKind::Reminder);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].due_at, Some(now() + 900_000));
}

#[test]
fn a_web_search_and_what_plays_and_notifications() {
    use iris_core::DeviceAction;
    let mut s = session("de");
    done(&one(&mut s, json!({"type":"search.web","query":"Rezept Kürbissuppe"})));
    assert_eq!(s.host.0.lock().unwrap().device, vec![DeviceAction::WebSearch { query: "Rezept Kürbissuppe".into() }]);
    // the fake phone has no player: it says so instead of inventing an answer; it has no notifications either
    assert_eq!(one(&mut s, json!({"type":"music.playing"})).kind, ReplyKind::Failed);
    done(&one(&mut s, json!({"type":"notification.read"})));
}

#[test]
fn a_reply_to_a_notification_always_asks_before_it_sends() {
    let mut s = session("de");
    let r = one(&mut s, json!({"type":"notification.reply","message":"Bin gleich da","from":"Anna"}));
    // no notification to answer here: nothing is sent, confirmed or not
    assert_eq!(r.kind, ReplyKind::Failed, "{}", r.text);
    let r = confirmed(&mut s, json!({"type":"notification.reply","message":"Bin gleich da","from":"Anna"}));
    assert_eq!(r.kind, ReplyKind::Failed, "{}", r.text);
}

#[test]
fn many_items_for_two_lists_are_two_actions() {
    // "Döner, Waschmittel, Milch, Zucchini, Gurke, Paprika auf die Einkaufsliste und noch Schuhe auf die To-do-Liste"
    let mut s = session("de");
    let titles = |titles: &[&str]| titles.iter().map(|title| json!({"title": title})).collect::<Vec<_>>();
    run(&mut s, json!([
        {"type":"list.add","list":"Einkauf","items":titles(&["Döner","Waschmittel","Milch","Zucchini","Gurke","Paprika"])},
        {"type":"list.add","list":"Klamotten kaufen","items":titles(&["Schuhe"])}])).iter().for_each(done);
    let on = |s: &Session, list: &str| items(s).into_iter().filter(|(on, _, open)| on == list && *open).count();
    assert_eq!((on(&s, "Einkauf"), on(&s, "Klamotten kaufen")), (6, 1));
    done(&one(&mut s, json!({"type":"list.check","list":"Einkauf"})));
    assert_eq!((on(&s, "Einkauf"), on(&s, "Klamotten kaufen")), (0, 1));
    // a call without an item is not valid
    let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
    assert!(registry().check(&json!({"type":"list.add","list":"Einkauf","items":[]}), &all, &zoned()).is_err());
}

// ---- changing what Iris keeps, weekday repeats and taking the last change back ------------------------------

#[test]
fn a_reminder_repeats_on_certain_weekdays_and_keeps_its_time_when_renamed() {
    for (lang, title, new) in [("de", "Sport", "Fußballtraining"), ("en", "Sports", "Football practice")] {
        let mut s = session(lang);
        // "jeden Montag und Donnerstag um 18 Uhr": the first of those days is the date
        done(&one(&mut s, json!({"type":"reminder.create","title":title,"date":"2026-11-19","time":"18:00","days":["thu","mon"]})));
        let r = all(&s, EntryKind::Reminder).remove(0);
        assert_eq!((r.repeat.as_str(), r.due_at), ("days:1,4", Some(ms("2026-11-19T18:00"))), "{lang}");
        let reply = one(&mut s, json!({"type":"reminder.rename","title":title,"new_title":new}));
        done(&reply);
        assert!(reply.text.contains(new), "{lang}: {}", reply.text);
        let renamed = all(&s, EntryKind::Reminder).remove(0);
        assert_eq!((renamed.id.as_str(), renamed.title.as_str(), renamed.due_at, renamed.repeat.as_str()), (r.id.as_str(), new, r.due_at, "days:1,4"), "{lang}");
        // still to come: planned again, once
        assert_eq!(s.host.0.lock().unwrap().scheduled, vec![r.id.clone()], "{lang}");
        assert_eq!(one(&mut s, json!({"type":"reminder.rename","title":"Gibt es nicht","new_title":"x"})).kind, ReplyKind::Failed, "{lang}");
    }
}

#[test]
fn items_move_to_another_list_and_get_a_new_name() {
    for (lang, from, to) in [("de", "Einkauf", "Drogerie"), ("en", "Shopping", "Pharmacy")] {
        let mut s = session(lang);
        done(&one(&mut s, json!({"type":"list.add","list":from,"items":[{"title":"Zahnpasta"},{"title":"Milch"}]})));
        let (paste, milk) = (item_id(&mut s, "Zahnpasta"), item_id(&mut s, "Milch"));
        // a list that is not there is not made by the way
        let missing = one(&mut s, json!({"type":"list.move_item","ids":[paste],"list":to}));
        assert_eq!((missing.kind, items(&s).len()), (ReplyKind::Failed, 2), "{lang}");
        done(&one(&mut s, json!({"type":"list.create","list":to})));
        let moved = one(&mut s, json!({"type":"list.move_item","ids":[paste],"list":to}));
        done(&moved);
        assert!(moved.text.contains(to), "{lang}: {}", moved.text);
        done(&one(&mut s, json!({"type":"list.update_item","id":milk,"title":"Hafermilch"})));
        assert_eq!(items(&s), [item(from, "Hafermilch", true), item(to, "Zahnpasta", true)], "{lang}");
    }
}

#[test]
fn clearing_a_list_a_folder_or_the_reminders_happens_once_the_user_confirmed() {
    let mut s = session("de");
    done(&one(&mut s, json!({"type":"list.add","list":"Einkauf","items":[{"title":"Brot"},{"title":"Käse"}]})));
    done(&one(&mut s, json!({"type":"list.add","list":"Baumarkt","items":[{"title":"Schrauben"}]})));
    done(&confirmed(&mut s, json!({"type":"list.delete_items","list":"Einkauf"})));
    assert_eq!(items(&s), [item("Baumarkt", "Schrauben", true)], "only the named list is emptied");
    done(&one(&mut s, json!({"type":"note.create_folder","folder":"Ideen/Garten"})));
    done(&one(&mut s, json!({"type":"note.create","title":"Hochbeet","folder":"Ideen/Garten"})));
    done(&one(&mut s, json!({"type":"note.create","title":"Milch"})));
    done(&confirmed(&mut s, json!({"type":"note.delete_folder","folder":"Ideen"})));
    assert_eq!(notes(&s), ["Milch"], "only what is in the folder goes");
    done(&one(&mut s, json!({"type":"reminder.create","title":"Zahnarzt","date":"2026-11-20","time":"09:00"})));
    done(&confirmed(&mut s, json!({"type":"reminder.clear"})));
    assert!(all(&s, EntryKind::Reminder).is_empty());
    assert!(s.host.0.lock().unwrap().scheduled.is_empty(), "nothing rings any more");
    assert!(!s.engine.has_question());
}

#[test]
fn the_last_change_is_taken_back() {
    for lang in ["de", "en"] {
        let mut s = session(lang);
        done(&one(&mut s, json!({"type":"list.add","list":"Einkauf","items":[{"title":"Brot"}]})));
        let bread = item_id(&mut s, "Brot");
        done(&confirmed(&mut s, json!({"type":"list.delete_items","ids":[bread]})));
        assert_eq!(items(&s), [], "{lang}");
        done(&one(&mut s, json!({"type":"entry.undo"})));
        assert_eq!(items(&s), [item("Einkauf", "Brot", true)], "{lang}: the removal is undone");
        // once more: the request before that one
        done(&one(&mut s, json!({"type":"entry.undo"})));
        assert_eq!(items(&s), [], "{lang}: the item was added by a request too");
        // nothing more to take back: said so, nothing changes
        let again = one(&mut s, json!({"type":"entry.undo"}));
        done(&again);
        assert_eq!(again.tool_result()["error"], "nothing_to_undo", "{lang}");
    }
}

#[test]
fn a_reply_to_a_chat_keeps_its_sentences() {
    let mut s = session("de");
    s.host.0.lock().unwrap().notices = vec![iris_core::Notice { key: "k1".into(), app: "Signal".into(), title: "Sam".into(), text: "Kommst du?".into(), can_reply: true }];
    done(&confirmed(&mut s, json!({"type":"notification.reply","message":"Ja. Bin in zehn Minuten da!","from":"Sam"})));
    assert_eq!(s.host.0.lock().unwrap().replies, vec![("k1".to_string(), "Ja. Bin in zehn Minuten da!".to_string())]);
}
