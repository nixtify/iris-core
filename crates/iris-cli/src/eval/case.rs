//! The format of an eval case, `evals/<name>.toml` (evals/README.md): the world at the start, what the user says,
//! and the state the world must be in at the end.

use iris_agent::persona::Character;
use jiff::civil::{Date, DateTime, Time};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The clock of every case that names none: Wednesday, 2026-11-18, 14:00 in Berlin, as in the tests.
pub const DEFAULT_NOW: &str = "2026-11-18T14:00";
pub const DEFAULT_ZONE: &str = "Europe/Berlin";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// What the case measures, for the reader.
    #[serde(default)]
    pub title: String,
    /// Why the case cannot pass with today's tools. It runs, and the report counts it apart, never as passed.
    #[serde(default)]
    pub pending: Option<String>,
    #[serde(default)]
    pub world: World,
    #[serde(rename = "turn")]
    pub turns: Vec<Turn>,
    #[serde(default)]
    pub expect: Expect,
}

/// One thing the user says.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    pub say: String,
    /// The turn is expected to ask for a confirmation, and this is what the user does. Without it a confirmation is not
    /// expected and fails the case.
    #[serde(default)]
    pub confirm: Option<Confirm>,
    /// Words this turn's answer must contain (case does not matter); `[expect] answer` checks the last answer.
    #[serde(default)]
    pub answer: Vec<String>,
    /// Groups of words: this turn's answer must contain at least one of each group.
    #[serde(default)]
    pub answer_one_of: Vec<Vec<String>>,
    /// How many sentences Iris may say before this turn's answer.
    #[serde(default)]
    pub interims: Option<Interims>,
    /// Words none of these sentences may contain.
    #[serde(default)]
    pub interims_lack: Vec<String>,
    /// What the user says while Iris works on this turn.
    #[serde(default)]
    pub interject: Option<Interject>,
    /// The user stops this turn right after its n-th action.
    #[serde(default)]
    pub stop_after: Option<usize>,
    /// The user interrupted the answer before this turn, and this is as far as they heard it.
    #[serde(default)]
    pub heard: Option<String>,
}

/// A sentence into the running turn, right after its n-th action.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interject {
    pub after: usize,
    pub say: String,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interims {
    #[serde(default)]
    pub min: usize,
    pub max: usize,
}

/// What the user does when Iris asks for a yes.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Confirm {
    /// Ticks (true) or dismisses (false) it.
    Direct(bool),
    /// `"open"`: says something else next, or answers in words.
    Later(Open),
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Open {
    Open,
}

/// The world at the start: the clock, the phone's data and what the phone answers.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct World {
    /// Local date and time, `YYYY-MM-DDTHH:MM`.
    pub now: String,
    /// IANA time zone.
    pub zone: String,
    pub lang: String,
    /// The case is a conversation out loud: every turn is sent as `spoken`.
    pub spoken: bool,
    /// Who speaks and where its dials stand; the standard pack with its standard dials without it.
    pub persona: Persona,
    /// What Iris knows about the user: sent with the request and answered by `memory.recall`.
    pub memory: Vec<String>,
    /// Capabilities the phone does not have (`Phone::has_capability`); every other one is there.
    pub missing: Vec<String>,
    pub settings: BTreeMap<String, String>,
    /// Entries the core keeps: reminders, notes, list items, timers.
    pub entries: Vec<EntrySpec>,
    /// The host shows drafts: a larger change of notes and lists is proposed as a whole and lands on a yes.
    pub drafts: bool,
    pub lessons: Vec<Lesson>,
    pub homework: Vec<Homework>,
    /// The school's exams cannot be read, and this is the code (`failed`, `denied`).
    pub exams_unread: Option<String>,
    pub events: Vec<Event>,
    pub weather: Weather,
    /// The lists of the task app.
    pub task_lists: Vec<String>,
    pub tasks: Vec<Task>,
    /// Notifications of other apps, read by `notification.read`.
    pub notifications: Vec<Notification>,
    /// Fixed answers of host actions, by action id (`"music.control" = { ok = true, confirmed = false }`); they go before
    /// what the world says.
    /// A host action that is neither simulated nor listed here answers `{"ok": false, "error": "unavailable"}`.
    pub answers: BTreeMap<String, Value>,
}

impl Default for World {
    fn default() -> Self {
        Self {
            now: DEFAULT_NOW.into(),
            zone: DEFAULT_ZONE.into(),
            lang: "de".into(),
            spoken: false,
            persona: Persona::default(),
            memory: Vec::new(),
            missing: Vec::new(),
            settings: BTreeMap::new(),
            entries: Vec::new(),
            drafts: false,
            lessons: Vec::new(),
            homework: Vec::new(),
            exams_unread: None,
            events: Vec::new(),
            weather: Weather::default(),
            task_lists: Vec::new(),
            tasks: Vec::new(),
            notifications: Vec::new(),
            answers: BTreeMap::new(),
        }
    }
}

/// Who speaks, as the app sends it with a request: the persona pack (`personas/<id>/`), the form of address and the
/// positions of the dials, counted from 0. What is not named stands on its default.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Persona {
    pub id: Option<String>,
    pub address: Option<String>,
    pub dials: BTreeMap<String, usize>,
}

impl Persona {
    /// The `persona` of `agent_turn`. For the app a part that no longer exists falls back on its default; here it is an
    /// error, since the case would measure something else.
    pub fn choice(&self) -> Result<Value, String> {
        let choice = json!(self);
        let (_, fell_back) = Character::chosen(&choice);
        if fell_back.is_empty() { Ok(choice) } else { Err(format!("world.persona: the packs in personas/ lack {}", json!(fell_back))) }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntrySpec {
    /// `reminder`, `note`, `list_item` or `timer`.
    pub kind: String,
    pub title: String,
    /// The list of a list item, and the section it is in there; both are made when they are missing.
    #[serde(default)]
    pub list: String,
    #[serde(default)]
    pub section: String,
    #[serde(default)]
    pub quantity: Option<f64>,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub remark: String,
    /// Local date and time.
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub done: bool,
    /// The path of a note's folder, such as `Schule/Mathe`; it is made when it is missing. Without it the inbox.
    #[serde(default)]
    pub folder: String,
    /// The text of a note, which has only a title without it.
    #[serde(default)]
    pub body: String,
}

/// One lesson of the timetable. `state` as the app reports it: regular, cancelled, changed, irregular, exam.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    pub date: String,
    pub start: String,
    pub end: String,
    pub subject: String,
    #[serde(default)]
    pub room: String,
    #[serde(default)]
    pub teacher: String,
    #[serde(default = "regular")]
    pub state: String,
    /// The short name of the subject, when it differs.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub short: String,
    /// What the school says about it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub info: String,
    /// The lessons it takes the place of. The app has it only with `irregular` and `exam`: a `changed` lesson hides none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<Replaced>,
}

/// A lesson another one stands in for.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Replaced {
    pub subject: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub short: String,
    #[serde(default = "regular")]
    pub state: String,
}

fn regular() -> String {
    "regular".into()
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Homework {
    /// Null when the school names no day.
    #[serde(default)]
    pub due: Option<String>,
    pub subject: String,
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub date: String,
    #[serde(default, serialize_with = "time_or_null")]
    pub start: String,
    #[serde(default, serialize_with = "time_or_null")]
    pub end: String,
    pub title: String,
    #[serde(default)]
    pub all_day: bool,
    /// Only when it ends on another day than `date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_date: Option<String>,
}

/// The phone gives no time for an all-day event.
fn time_or_null<S: serde::Serializer>(time: &str, s: S) -> Result<S::Ok, S::Error> {
    if time.is_empty() {
        s.serialize_none()
    } else {
        s.serialize_str(time)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Weather {
    pub place: String,
    pub unit: String,
    pub days: Vec<WeatherDay>,
    pub hours: Vec<WeatherHour>,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherDay {
    pub date: String,
    pub condition: String,
    pub low: f64,
    pub high: f64,
    pub rain_chance: u8,
    /// The temperature now, for today.
    #[serde(default)]
    pub temperature: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherHour {
    /// Local date and time of the hour; the phone reports only `HH:MM`.
    pub time: String,
    pub temperature: f64,
    pub condition: String,
    pub rain_chance: u8,
}

/// A task that is already in the task app.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub title: String,
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub done: bool,
}

/// A notification of another app.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notification {
    pub app: String,
    /// Who it is from, as its title says.
    pub from: String,
    pub text: String,
}

/// The state at the end. Each check is a table of fields that one object of its kind must match: a value matches
/// itself, `{ contains = "text" }` any value that contains the text (case does not matter), a table the fields it
/// names. `count = n`: exactly n objects match (0: none may).
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Expect {
    /// Words the last answer must contain (case does not matter). The wording is never checked beyond these.
    pub answer: Vec<String>,
    /// Groups of words: the last answer must contain at least one of each group, for what can be said in more than one
    /// way ("10 Minuten", "zehn Minuten").
    pub answer_one_of: Vec<Vec<String>>,
    /// Words the last answer must not contain.
    pub answer_lacks: Vec<String>,
    /// Most requests to the model in the whole case. Shows whether a model makes calls that do not depend on each
    /// other in one reply.
    pub max_rounds: Option<usize>,
    /// Entries the core keeps: `kind`, `title`, `list`, `due` (local time), `done`, `repeat`, of a note `kind`, `title`,
    /// `folder` (its path, empty at the top level), `body`, `tags` and `pinned`; of a timer sequence also `steps` (`name`, `seconds`, `wait`), `rounds` and `step`, counted from 1 over all rounds.
    pub entry: Vec<Check>,
    /// The phone's own actions (`Phone::call`): `action`, `args`.
    pub call: Vec<Check>,
    /// Every tool that was carried out: `id`, `args`, `ok`.
    pub tool: Vec<Check>,
    /// Events written to the calendar: `title`, `start` (local time), `minutes`, `repeat`.
    pub event: Vec<Check>,
    /// Tasks given to the task app: `title`, `due` (local time or date), `list`, `date_only`.
    pub task: Vec<Check>,
}

#[derive(Debug, Deserialize)]
pub struct Check {
    #[serde(default)]
    pub count: Option<usize>,
    #[serde(flatten)]
    pub fields: serde_json::Map<String, Value>,
}

impl Case {
    /// Reads a case and checks what serde cannot: dates and times, kinds, at least one turn.
    pub fn parse(source: &str) -> Result<Self, String> {
        let case: Case = toml::from_str(source).map_err(|e| e.to_string())?;
        case.validate()?;
        Ok(case)
    }

    fn validate(&self) -> Result<(), String> {
        let w = &self.world;
        if self.turns.is_empty() {
            return Err("a case needs at least one [[turn]]".into());
        }
        if let Some(turn) = self.turns.iter().find(|t| t.say.trim().is_empty()) {
            return Err(format!("a turn says nothing: {turn:?}"));
        }
        let interjects = self.turns.iter().filter_map(|t| t.interject.as_ref());
        if interjects.clone().any(|i| i.say.trim().is_empty()) {
            return Err("interject.say says nothing".into());
        }
        if interjects.map(|i| i.after).chain(self.turns.iter().filter_map(|t| t.stop_after)).any(|after| after == 0) {
            return Err("interject.after and stop_after count from 1: something can only be said into a turn that has begun".into());
        }
        if self.pending.as_ref().is_some_and(|p| p.trim().is_empty()) {
            return Err("pending needs a reason".into());
        }
        if self.expect.max_rounds == Some(0) {
            return Err("expect.max_rounds must be at least 1: every case asks the model".into());
        }
        let groups = self.expect.answer_one_of.iter().chain(self.turns.iter().flat_map(|t| &t.answer_one_of));
        if groups.into_iter().any(|group| group.is_empty() || group.iter().any(|word| word.trim().is_empty())) {
            return Err("answer_one_of: a group needs words, and none of them may be empty".into());
        }
        jiff::tz::TimeZone::get(&w.zone).map_err(|e| format!("world.zone {:?}: {e}", w.zone))?;
        datetime("world.now", &w.now)?;
        w.persona.choice()?;
        for e in &w.entries {
            if !["reminder", "note", "list_item", "timer"].contains(&e.kind.as_str()) {
                return Err(format!("world.entries: unknown kind {:?}", e.kind));
            }
            e.due.as_deref().map(|d| datetime("world.entries.due", d)).transpose()?;
            let of_an_item = !e.section.is_empty() || e.quantity.is_some() || !e.unit.is_empty() || !e.remark.is_empty();
            if e.kind != "list_item" && of_an_item {
                return Err(format!("world.entries: section, quantity, unit and remark belong to a list_item, and {:?} is a {}", e.title, e.kind));
            }
            let (of_a_note, of_others) = (!e.folder.is_empty() || !e.body.is_empty(), !e.list.is_empty() || e.due.is_some() || e.done);
            if if e.kind == "note" { of_others } else { of_a_note } {
                return Err(format!("world.entries: a field of {:?} does not belong to a {}: folder and body are a note's, list, due and done are not", e.title, e.kind));
            }
        }
        for l in &w.lessons {
            date("world.lessons.date", &l.date)?;
            time("world.lessons.start", &l.start)?;
            time("world.lessons.end", &l.end)?;
            if !l.replaces.is_empty() && !["irregular", "exam"].contains(&l.state.as_str()) {
                return Err(format!("world.lessons: only an irregular lesson or an exam replaces others, not a {} one", l.state));
            }
        }
        for h in &w.homework {
            h.due.as_deref().map(|d| date("world.homework.due", d)).transpose()?;
        }
        for e in &w.events {
            date("world.events.date", &e.date)?;
            e.end_date.as_deref().map(|d| date("world.events.end_date", d)).transpose()?;
            if !e.all_day {
                time("world.events.start", &e.start)?;
                time("world.events.end", &e.end)?;
            }
        }
        for d in &w.weather.days {
            date("world.weather.days.date", &d.date)?;
        }
        for h in &w.weather.hours {
            datetime("world.weather.hours.time", &h.time)?;
        }
        for t in &w.tasks {
            t.due.as_deref().map(|d| date("world.tasks.due", d)).transpose()?;
        }
        if let Some((id, _)) = w.answers.iter().find(|(_, v)| !v.is_object()) {
            return Err(format!("world.answers.{id:?} must be a table"));
        }
        Ok(())
    }
}

fn date(field: &str, value: &str) -> Result<Date, String> {
    value.parse().map_err(|e| format!("{field} {value:?} is no date (YYYY-MM-DD): {e}"))
}

fn time(field: &str, value: &str) -> Result<Time, String> {
    value.parse().map_err(|e| format!("{field} {value:?} is no time (HH:MM): {e}"))
}

fn datetime(field: &str, value: &str) -> Result<DateTime, String> {
    value.parse().map_err(|e| format!("{field} {value:?} is no local date and time (YYYY-MM-DDTHH:MM): {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_case_with_defaults_parses() {
        let case = Case::parse("[[turn]]\nsay = \"Wie spät ist es?\"\n[[expect.call]]\naction = \"clock.time\"\ncount = 0\n").unwrap();
        assert_eq!((case.world.now.as_str(), case.world.zone.as_str(), case.world.lang.as_str()), (DEFAULT_NOW, DEFAULT_ZONE, "de"));
        assert_eq!(case.expect.call[0].count, Some(0));
        assert_eq!(case.expect.call[0].fields["action"], "clock.time");
    }

    #[test]
    fn a_confirmation_is_ticked_dismissed_or_left_open() {
        let confirm = |value: &str| Case::parse(&format!("[[turn]]\nsay = \"x\"\nconfirm = {value}")).map(|c| c.turns[0].confirm);
        assert_eq!(confirm("true"), Ok(Some(Confirm::Direct(true))));
        assert_eq!(confirm("\"open\""), Ok(Some(Confirm::Later(Open::Open))));
        assert!(confirm("\"yes\"").is_err());
    }

    #[test]
    fn mistakes_in_a_case_are_named() {
        let err = |s: &str| Case::parse(s).unwrap_err();
        assert!(err("title = \"x\"").contains("turn"), "no turn");
        assert!(err("[[turn]]\nsay = \"x\"\n[world]\nnow = \"morgen\"").contains("world.now"));
        assert!(err("[[turn]]\nsay = \"x\"\n[[world.lessons]]\ndate = \"2026-11-19\"\nstart = \"8\"\nend = \"08:45\"\nsubject = \"Mathe\"").contains("world.lessons.start"));
        let changed = "date = \"2026-11-19\"\nstart = \"08:00\"\nend = \"08:45\"\nsubject = \"Mathe\"\nstate = \"changed\"\nreplaces = [{ subject = \"Deutsch\" }]";
        assert!(err(&format!("[[turn]]\nsay = \"x\"\n[[world.lessons]]\n{changed}")).contains("changed"), "the app never says so");
        assert!(err("[[turn]]\nsay = \"x\"\n[world]\ncolour = 1").contains("colour"), "unknown fields are refused");
        assert!(err("[[turn]]\nsay = \"x\"\n[expect]\nmax_rounds = 0").contains("max_rounds"));
        assert!(err("[[turn]]\nsay = \"x\"\n[expect]\nanswer_one_of = [[]]").contains("answer_one_of"));
        assert!(err("[[turn]]\nsay = \"x\"\n[expect]\nanswer_one_of = [[\"zehn\", \"\"]]").contains("answer_one_of"), "an empty word is in every answer");
        assert!(err("[[turn]]\nsay = \"x\"\nanswer_one_of = [[]]").contains("answer_one_of"));
        assert!(err("[[turn]]\nsay = \"x\"\n[world]\npersona = { id = \"nobody\" }").contains("nobody"));
        assert!(err("[[turn]]\nsay = \"x\"\n[world]\npersona = { dials = { humour = 1 } }").contains("humour"));
        assert!(err("[[turn]]\nsay = \"x\"\n[world]\npersona = { id = \"iris\", dials = { humor = 9 } }").contains("\"what\":\"step\""));
        assert!(err("[[turn]]\nsay = \"x\"\n[world]\npersona = { address = \"royal\" }").contains("address"));
        assert!(err("[[turn]]\nsay = \"x\"\n[[world.entries]]\nkind = \"note\"\ntitle = \"Milch\"\nlist = \"Einkauf\"").contains("does not belong"));
        assert!(err("[[turn]]\nsay = \"x\"\n[[world.entries]]\nkind = \"list_item\"\ntitle = \"Milch\"\nfolder = \"Einkauf\"").contains("does not belong"));
        assert!(err("[[turn]]\nsay = \"x\"\ninterject = { after = 0, say = \"y\" }").contains("interject"));
        assert!(err("[[turn]]\nsay = \"x\"\ninterject = { after = 1, say = \" \" }").contains("interject"));
        assert!(err("[[turn]]\nsay = \"x\"\nstop_after = 0").contains("stop_after"));
        assert!(err("pending = \" \"\n[[turn]]\nsay = \"x\"").contains("reason"));
        assert!(err("[[turn]]\nsay = \"x\"\n[world.answers]\n\"joke.tell\" = 3").contains("joke.tell"));
    }
}
