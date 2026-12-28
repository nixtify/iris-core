//! The phone of an eval: it answers the core from the case's `[world]` and keeps what the core changed, so the checks
//! can look at the end state. Only data is simulated; nothing here decides for the model.

use super::answers;
use super::case::{Notification, World};
use super::interrupt::Interruptions;
use iris_core::{Entry, EntryKind, ExternalEvent, ExternalTask, LangPack, Notice};
use iris_ffi::{Phone, Workspace};
use iris_store::lists::{Content, Due, DueTime};
use iris_store::notes::{self, folder, note, Sort};
use iris_store::workspace::Origin;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// Everything the phone knows and everything the core did to it.
pub struct State {
    pub world: World,
    pub now_ms: i64,
    /// What the phone stores for the core; notes and lists are in the workspace.
    pub entries: Vec<Entry>,
    pub workspace: Arc<Workspace>,
    /// Where the files of the workspace are, when it has drafts.
    _drafts_dir: Option<TempDir>,
    /// Memory facts, changed by `memory.remember` and `memory.forget`.
    pub facts: Vec<String>,
    /// The phone's own actions the model called, with their checked arguments.
    pub calls: Vec<(String, Value)>,
    pub events: Vec<ExternalEvent>,
    /// Tasks given to the task app, with the name of the list they went to.
    pub tasks: Vec<(ExternalTask, String)>,
    /// What the core sent that the phone could not read: a bug of the core, reported as an error of the case.
    pub problems: Vec<String>,
    /// When the running turn started, and when its first text was shown.
    turn_start: Option<Instant>,
    first_text: Option<Duration>,
    /// What Iris said in this turn before the answer.
    interims: Vec<String>,
    interruptions: Interruptions,
}

/// The local `YYYY-MM-DDTHH:MM` in `zone` as milliseconds.
pub fn local_ms(local: &str, zone: &str) -> Result<i64, String> {
    let dt: DateTime = local.parse().map_err(|e| format!("{local:?}: {e}"))?;
    let tz = TimeZone::get(zone).map_err(|e| format!("{zone:?}: {e}"))?;
    Ok(tz.to_ambiguous_zoned(dt).compatible().map_err(|e| e.to_string())?.timestamp().as_millisecond())
}

/// Milliseconds as the local `YYYY-MM-DDTHH:MM` in `zone`.
pub fn local_time(ms: i64, zone: &str) -> String {
    match (Timestamp::from_millisecond(ms), TimeZone::get(zone)) {
        (Ok(t), Ok(tz)) => t.to_zoned(tz).strftime("%Y-%m-%dT%H:%M").to_string(),
        _ => format!("{ms} ms"),
    }
}

fn kind(word: &str) -> EntryKind {
    match word {
        "reminder" => EntryKind::Reminder,
        _ => EntryKind::Timer,
    }
}

pub fn kind_word(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Reminder => "reminder",
        EntryKind::Note => "note",
        EntryKind::Timer => "timer",
        EntryKind::ListItem => "list_item",
    }
}

/// The notes and list items of the case in a workspace whose ids are the same in every run (`n001`, `n002`), so that a
/// cassette can name them.
///
/// A draft needs files of its own, so a case with drafts gets a directory, which lives as long as the case does.
fn workspace(world: &World, now_ms: i64) -> Result<(Arc<Workspace>, Option<TempDir>), String> {
    let count = AtomicUsize::new(0);
    let ids = move || format!("n{:03}", count.fetch_add(1, Ordering::Relaxed) + 1);
    let dir = world.drafts.then(tempfile::tempdir).transpose().map_err(|e| e.to_string())?;
    let store = dir.as_ref().map_or_else(iris_store::Workspace::in_memory, |dir| iris_store::Workspace::open(dir.path()));
    let store = store.map_err(|e| e.to_string())?.with_clock(move || now_ms).with_ids(ids);
    let packs = LangPack::builtin();
    let inbox = packs.iter().find(|pack| pack.code == world.lang).map(|pack| pack.messages.get("workspace.inbox", &[])).unwrap_or_default();
    let step = store.begin_step(Origin::User, None, "").map_err(|e| e.to_string())?;
    for spec in world.entries.iter().filter(|e| e.kind == "note") {
        let add = |e: &mut iris_store::workspace::Edit| {
            let mut at = None;
            for name in folder::parts(&spec.folder) {
                at = Some(match folder::child(e, at.as_deref(), name)? {
                    Some(id) => id,
                    None => folder::create(e, at.as_deref(), name, Sort::default())?,
                });
            }
            let folder = at.map_or_else(|| notes::inbox(e, &inbox), Ok)?;
            note::create(e, Some(&folder), &spec.title, &spec.body)
        };
        store.try_edit(&step, add).map_err(|e| format!("world.entries {:?}: {e}", spec.title))?;
    }
    for spec in world.entries.iter().filter(|e| e.kind == "list_item") {
        let due = spec.due.as_deref().and_then(|due| due.split_once('T'));
        let due = due.map(|(date, time)| Due { date: date.into(), time: Some(DueTime { time: time.into(), zone: world.zone.clone() }) });
        let content = Content { quantity: spec.quantity, unit: spec.unit.clone(), remark: spec.remark.clone(), due, ..Content::titled(&spec.title) };
        store.try_edit(&step, |e| crate::lists::put(e, &spec.list, &spec.section, &content, spec.done)).map_err(|e| format!("world.entries {:?}: {e}", spec.title))?;
    }
    store.end_step(&step).map_err(|e| e.to_string())?;
    Ok((Workspace::over(store), dir))
}

impl State {
    /// The world at the start of a case. The case was validated, so its times parse.
    pub fn new(world: World) -> Result<Self, String> {
        let now_ms = local_ms(&world.now, &world.zone)?;
        let mut entries = Vec::new();
        for (i, e) in world.entries.iter().enumerate().filter(|(_, e)| matches!(e.kind.as_str(), "reminder" | "timer")) {
            let mut entry = Entry::new(format!("seed-{i}"), kind(&e.kind), e.title.clone(), now_ms, &world.zone);
            entry.due_at = e.due.as_deref().map(|d| local_ms(d, &world.zone)).transpose()?;
            entry.pending = !e.done;
            entries.push(entry);
        }
        let facts = world.memory.clone();
        let (workspace, drafts_dir) = workspace(&world, now_ms)?;
        Ok(Self { world, now_ms, entries, workspace, _drafts_dir: drafts_dir, facts, calls: Vec::new(), events: Vec::new(), tasks: Vec::new(), problems: Vec::new(), turn_start: None, first_text: None, interims: Vec::new(), interruptions: Interruptions::default() })
    }

    /// The memory text a request carries, one fact per line.
    pub fn memory(&self) -> String {
        self.facts.join("\n")
    }

    pub fn local(&self, ms: i64) -> String {
        local_time(ms, &self.world.zone)
    }

    fn unreadable<T>(&mut self, what: &str, error: &serde_json::Error) -> Option<T> {
        self.problems.push(format!("the core sent an unreadable {what}: {error}"));
        None
    }
}

/// The phone, shared between the core and the eval that looks at it afterwards.
#[derive(Clone)]
pub struct EvalPhone(pub Arc<Mutex<State>>);

impl EvalPhone {
    pub fn new(state: State) -> Self {
        Self(Arc::new(Mutex::new(state)))
    }

    /// A turn starts now; its time to the first text is measured from here. `interruptions`: what the user does meanwhile.
    pub fn start_turn(&self, interruptions: Interruptions) {
        let mut s = self.0.lock().unwrap();
        s.turn_start = Some(Instant::now());
        s.first_text = None;
        s.interims.clear();
        s.interruptions = interruptions;
    }

    /// Why something the user was to say or do in the running turn never came.
    pub fn not_interrupted(&self) -> Option<String> {
        self.0.lock().unwrap().interruptions.left()
    }

    /// What Iris said in the running turn before the answer.
    pub fn interims(&self) -> Vec<String> {
        self.0.lock().unwrap().interims.clone()
    }

    /// How long the running turn took to show its first text, if it showed one.
    pub fn first_text(&self) -> Option<Duration> {
        self.0.lock().unwrap().first_text
    }
}

impl Phone for EvalPhone {
    fn now_ms(&self) -> i64 {
        self.0.lock().unwrap().now_ms
    }
    fn zone(&self) -> String {
        self.0.lock().unwrap().world.zone.clone()
    }
    fn setting(&self, key: String) -> Option<String> {
        self.0.lock().unwrap().world.settings.get(&key).cloned()
    }
    /// Refused when the case takes `ring_timer` or `ring_reminder` away: the user would not notice that kind of entry.
    fn schedule(&self, entry: String) -> bool {
        let entry: Entry = match serde_json::from_str(&entry) {
            Ok(e) => e,
            Err(e) => return self.0.lock().unwrap().unreadable::<()>("alert", &e).is_some(),
        };
        self.has_capability(if entry.kind == EntryKind::Timer { "ring_timer" } else { "ring_reminder" }.into())
    }
    fn unschedule(&self, _id: String) {}
    fn has_capability(&self, name: String) -> bool {
        !self.0.lock().unwrap().world.missing.contains(&name)
    }
    fn call(&self, action: String, args: String, _consent: Option<String>) -> String {
        let args: Value = serde_json::from_str(&args).unwrap_or(Value::Null);
        let mut s = self.0.lock().unwrap();
        s.calls.push((action.clone(), args.clone()));
        answers::answer(&mut s, &action, &args).to_string()
    }
    fn prepare(&self, _action: String, _args: String) -> String {
        json!({"ask": false}).to_string()
    }
    fn agent_event(&self, event: String) {
        let event: Value = serde_json::from_str(&event).unwrap_or(Value::Null);
        let due = self.0.lock().unwrap().interruptions.after(&event);
        for failed in due.into_iter().filter_map(|due| due.happens().err()) {
            self.0.lock().unwrap().problems.push(failed);
        }
        if event["kind"] != "say" {
            return;
        }
        let mut s = self.0.lock().unwrap();
        if s.first_text.is_none() {
            s.first_text = s.turn_start.map(|t| t.elapsed());
        }
        if event["state"] == "interim" {
            s.interims.push(event["text"].as_str().unwrap_or_default().to_string());
        }
    }
    fn task_lists(&self) -> Option<String> {
        let s = self.0.lock().unwrap();
        if s.world.missing.iter().any(|m| m == "tasks") {
            return None;
        }
        let lists: Vec<Value> = s.world.task_lists.iter().enumerate().map(|(i, name)| json!({"id": format!("list-{}", i + 1), "name": name})).collect();
        Some(Value::Array(lists).to_string())
    }
    fn create_task(&self, task: String) -> Option<String> {
        let mut s = self.0.lock().unwrap();
        let task: ExternalTask = match serde_json::from_str(&task) {
            Ok(t) => t,
            Err(e) => return s.unreadable("task", &e),
        };
        let by_id = task.list_id.as_ref().and_then(|id| id.strip_prefix("list-")?.parse::<usize>().ok()).and_then(|n| s.world.task_lists.get(n.checked_sub(1)?));
        let list = by_id.or(s.world.task_lists.first()).cloned().unwrap_or_else(|| "Tasks".into());
        s.tasks.push((task, list.clone()));
        Some(list)
    }
    fn create_event(&self, event: String) -> Option<String> {
        let mut s = self.0.lock().unwrap();
        match serde_json::from_str(&event) {
            Ok(event) => s.events.push(event),
            Err(e) => return s.unreadable("event", &e),
        }
        Some("Calendar".into())
    }
    /// The clock app takes it and, as on most phones, does not say so.
    fn set_alarm(&self, alarm: String) -> Option<bool> {
        match serde_json::from_str::<iris_core::AlarmRequest>(&alarm) {
            Ok(_) => Some(false),
            Err(e) => self.0.lock().unwrap().unreadable("alarm", &e),
        }
    }
    fn alarm_state(&self) -> String {
        "{}".into()
    }
    fn show_alarms(&self) -> bool {
        false
    }
    fn keep(&self, key: String, value: Option<String>) {
        let mut s = self.0.lock().unwrap();
        match value {
            Some(v) => s.world.settings.insert(key, v),
            None => s.world.settings.remove(&key),
        };
    }
    fn device(&self, _action: String) -> String {
        json!({"ok": false, "error": "missing"}).to_string()
    }
    fn restore(&self, _token: String) -> bool {
        false
    }
    fn now_playing(&self) -> Option<String> {
        None
    }
    fn notifications(&self, from: String) -> Option<String> {
        let s = self.0.lock().unwrap();
        let from = from.to_lowercase();
        let fits = |n: &&Notification| [&n.app, &n.from].iter().any(|name| name.to_lowercase().contains(&from));
        let notice = |(i, n): (usize, &Notification)| Notice { key: format!("notice-{}", i + 1), app: n.app.clone(), title: n.from.clone(), text: n.text.clone(), can_reply: false };
        let notices: Vec<Notice> = s.world.notifications.iter().enumerate().filter(|(_, n)| fits(n)).map(notice).collect();
        serde_json::to_string(&notices).ok()
    }
    fn reply_to(&self, _key: String, _message: String) -> bool {
        false
    }
    fn entries(&self, kind: Option<String>) -> String {
        let s = self.0.lock().unwrap();
        let list: Vec<&Entry> = s.entries.iter().filter(|e| kind.as_ref().is_none_or(|k| serde_json::to_value(e.kind).ok().as_ref().and_then(Value::as_str) == Some(k))).collect();
        serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
    }
    fn entry(&self, id: String) -> Option<String> {
        self.0.lock().unwrap().entries.iter().find(|e| e.id == id).and_then(|e| serde_json::to_string(e).ok())
    }
    fn put_entry(&self, entry: String) {
        let mut s = self.0.lock().unwrap();
        let entry: Entry = match serde_json::from_str(&entry) {
            Ok(e) => e,
            Err(e) => {
                s.unreadable::<()>("entry", &e);
                return;
            }
        };
        s.entries.retain(|e| e.id != entry.id);
        s.entries.push(entry);
    }
    fn delete_entry(&self, id: String) -> bool {
        let mut s = self.0.lock().unwrap();
        let before = s.entries.len();
        s.entries.retain(|e| e.id != id);
        s.entries.len() < before
    }
}
