//! The boundary a frontend links against.
//!
//! It is deliberately narrow: text goes in, a [`Reply`](iris_core::Reply) comes out as JSON, and
//! the frontend offers the device through one callback interface. Structured values cross as
//! JSON strings in the shapes `iris-core` serialises, so the generated bindings stay the same
//! when a field is added.

use iris_core::{AlarmState, Capability, Classifier, DeviceAction, DeviceResult, Engine, Entry, EntryKind, ExternalEvent, ExternalList, ExternalTask, Host, HostError, Notice, NowPlaying, Prediction, Store};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

uniffi::setup_scaffolding!();

// iris-core checks that a product is for one platform; this library is the phone's
#[cfg(feature = "product")]
const _: () = assert!(iris_core::modules::built_only_for(iris_core::modules::Profile::Mobile), "iris-ffi: the product is built for mobile and for nothing else");

mod agent;
mod cloud;
mod conversation;
mod history;
mod nlu;
mod persona;
mod understanding;
mod workspace;

pub use conversation::Heard;
pub use agent::{Http, HttpHeader, HttpRequest, HttpResponse, HttpSink, Interjection};
pub use history::{History, HistoryError};
pub use persona::{persona_check, personas, personas_load};
pub use workspace::{Workspace, WorkspaceError, WorkspaceListener};

/// What the device offers the core. Implemented by the app.
#[uniffi::export(callback_interface)]
pub trait Phone: Send + Sync {
    fn now_ms(&self) -> i64;
    /// IANA name of the time zone.
    fn zone(&self) -> String;
    fn setting(&self, key: String) -> Option<String>;

    /// Plan an alert for the entry (JSON of an entry). False when the user will not notice it: it could not be planned,
    /// or Iris may not show its notifications. The core then asks `has_capability` for the reason (`ring_timer` or
    /// `ring_reminder`) and never reports the entry as one that rings. A timer that cannot be set is taken back (`unschedule`); a reminder stays
    /// stored, and the app plans it again once the permission is there.
    fn schedule(&self, entry: String) -> bool;
    fn unschedule(&self, id: String);

    /// Whether the phone can do what a capability stands for right now: `schedule`, `tasks`, `calendar`, `alarm`, `device`,
    /// `notifications`, `http`, `location`, `school`, `research`, `tracker`, `lookups`, `memory`, `favorites` (and the
    /// others of `Capability`, in snake case). The model is offered only the actions the phone can
    /// carry out.
    ///
    /// Three names say how alerts arrive and take no action away: `ring_timer` and `ring_reminder`, Iris may show the
    /// notifications of timers or of reminders (asked after `schedule` answered false for such an entry);
    /// `ring_exact`, Iris may set exact alarms. Without `ring_exact` a timer or reminder is reported as one that may
    /// ring late.
    fn has_capability(&self, name: String) -> bool;

    /// Looks at one of the phone's own actions (`exec = "host"` in `modules/<id>/module.toml`, e.g. `call.start`) that the
    /// model wants to call, with its checked arguments (JSON object), **and changes nothing**. Asked once before every
    /// such call. Returns JSON:
    /// - `{"ask": false}`: nothing speaks against carrying it out. An action that always needs a yes still gets its
    ///   question.
    /// - `{"ask": true, "args": {...}, "facts": {...}, "consent": "genius.com"}`: the user must say yes first; all but
    ///   `ask` can be missing. `args` are the action's own arguments with the real names in them (the contact "Oma Erika"
    ///   for "Oma"): the question shows them, and [`Phone::call`] gets them. `facts` is what else the question should
    ///   say, such as the number. `consent` names the online service this yes also agrees to, and always asks. Send
    ///   `args` and `facts` for an action that always needs a yes too, whatever `ask` says.
    /// - `{"ok": false, "error": "not_found" | "ambiguous" | ..., "choices": [...]}`: there is nothing to ask about. The
    ///   model reads this as the result of its call, and nothing is carried out.
    ///
    /// Anything else counts as `failed`. Called on the thread that runs the turn.
    fn prepare(&self, action: String, args: String) -> String;

    /// Carries out one of the phone's own actions that the model called, with its checked arguments (JSON object).
    /// Returns JSON `{"ok": true, ...}` with what the model
    /// needs to know (data that was read, a short text), or `{"ok": false, "error": "<code>"}`. An action that needs
    /// the user's confirmation was confirmed before this is called.
    ///
    /// `consent`: the online service the user agreed to with exactly this action, as `prepare` named it. The app keeps
    /// the consent when it is the service of this action, and only here. Without a yes of the user it is `None`, and an
    /// action whose service has no consent answers `denied` without a request.
    ///
    /// Must be safe to call from several threads: actions that only read (`risk = "read"`) and that the model asked
    /// for together come at the same time, at most four, also on threads other than the one that runs the turn. An
    /// action that changes something never overlaps with another call.
    fn call(&self, action: String, args: String, consent: Option<String>) -> String;

    /// What happens while `agent_turn` or `agent_confirm` runs, as JSON: `turn` (the name the app gave the call), `seq`
    /// (1, 2, 3 … within it) and `kind`:
    /// - `say`: text for the user. `id`, `text` (all of it so far, without the model's thinking) and `state`: `open` while
    ///   it is written; then once `interim` (a sentence before or during the work: it stays, nothing replaces it),
    ///   `answer` (the text the result has too) or `dropped` (it broke off and is no part of the conversation).
    /// - `step`: an action is carried out. `id`, `action` (`school.homework`), `word` (what Iris works on, in the language
    ///   of the request: "Homework"), `state`: `started`, then `finished` with `ok` and, after a failure, `error`.
    ///
    /// One event at a time, in order, from several threads. The turn waits for it: return at once and call nothing of
    /// the core from here but `agent_interject` and `agent_stop`. An exception does not end the turn.
    fn agent_event(&self, event: String);

    /// The lists of the user's task app as JSON `[{"id","name"}]`; `None` when there is no such app.
    fn task_lists(&self) -> Option<String>;
    /// Creates a task (JSON of an external task). Returns the name of the list it went to.
    fn create_task(&self, task: String) -> Option<String>;
    /// Creates a calendar event (JSON of an external event). Returns the calendar's name.
    fn create_event(&self, event: String) -> Option<String>;

    /// Asks the clock app for an alarm (JSON `{"at_ms","hour","minute"}`). `None`: no clock app took it;
    /// `Some(true)`: the device confirmed it; `Some(false)`: handed over, no receipt.
    fn set_alarm(&self, alarm: String) -> Option<bool>;
    /// The phone's alarms at this moment, as JSON `{"next", "next_app", "hidden", "ringing"}`. `next`: the time of the next alarm
    /// that will ring, in milliseconds, or null. `next_app`: `"clock"` when it belongs to the clock app that dismissals go
    /// to, `"other"`, or `"unknown"`. `hidden`: the phone's next alarm is a timer or reminder of Iris itself, so `next` is
    /// null and what comes after it is not known; false when it is missing. `ringing`: something rings as an alarm that is not Iris; false when that cannot be
    /// told. What is missing or cannot be read counts as no alarm, `"unknown"` and false.
    fn alarm_state(&self) -> String;
    /// Opens the clock app's alarm list. False when there is none.
    fn show_alarms(&self) -> bool;

    /// Keeps a small value across restarts, read back through `setting`. `None` removes it.
    fn keep(&self, key: String, value: Option<String>);
    /// Changes the phone (JSON of a device action, `{"action": "volume", ...}`). Returns JSON
    /// `{"ok": true, "percent": 40, "restore": "token"}` or `{"ok": false, "error": "denied" | "missing" | "failed"}`.
    fn device(&self, action: String) -> String;
    /// Undoes a change with the token its result carried. False when that is no longer possible.
    fn restore(&self, token: String) -> bool;
    /// What the media player plays, as JSON `{"title","artist"}`; `"{}"` when it names no title; `None` when no player is reachable.
    fn now_playing(&self) -> Option<String>;
    /// Notifications of other apps as JSON `[{"key","app","title","text","can_reply"}]`, newest first; `None` without access.
    fn notifications(&self, from: String) -> Option<String>;
    /// Answers a notification. False when it cannot be answered any more.
    fn reply_to(&self, key: String, message: String) -> bool;

    /// Stored entries as a JSON array, of one kind ("REMINDER", "TIMER", "NOTE", "LIST_ITEM") or all.
    fn entries(&self, kind: Option<String>) -> String;
    fn entry(&self, id: String) -> Option<String>;
    fn put_entry(&self, entry: String);
    fn delete_entry(&self, id: String) -> bool;

}

struct Bridge(Arc<dyn Phone>);

impl Host for Bridge {
    fn now_ms(&self) -> i64 {
        self.0.now_ms()
    }
    fn zone(&self) -> String {
        self.0.zone()
    }
    fn has(&self, capability: Capability) -> bool {
        let name = serde_json::to_value(capability).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        self.0.has_capability(name)
    }
    fn setting(&self, key: &str) -> Option<String> {
        self.0.setting(key.to_string())
    }
    fn schedule(&self, entry: &Entry) -> Result<(), HostError> {
        let json = serde_json::to_string(entry).map_err(|e| HostError::Failed(e.to_string()))?;
        if self.0.schedule(json) {
            return Ok(());
        }
        // the user can switch off the notifications of timers and of reminders separately
        let ring = if entry.kind == EntryKind::Timer { Capability::RingTimer } else { Capability::RingReminder };
        Err(if self.has(ring) { HostError::Failed("not planned".into()) } else { HostError::Denied })
    }
    fn unschedule(&self, id: &str) {
        self.0.unschedule(id.to_string());
    }
    fn set_alarm(&self, alarm: &iris_core::AlarmRequest) -> Result<bool, HostError> {
        let json = serde_json::to_string(alarm).map_err(|e| HostError::Failed(e.to_string()))?;
        self.0.set_alarm(json).ok_or(HostError::Unavailable)
    }
    fn alarm_state(&self) -> AlarmState {
        // an object, and nothing else: serde would also read a list, value by value
        let object: Option<serde_json::Map<String, serde_json::Value>> = serde_json::from_str(&self.0.alarm_state()).ok();
        object.and_then(|state| serde_json::from_value(state.into()).ok()).unwrap_or_default()
    }
    fn show_alarms(&self) -> Result<(), HostError> {
        self.0.show_alarms().then_some(()).ok_or(HostError::Unavailable)
    }
    fn keep(&self, key: &str, value: Option<&str>) {
        self.0.keep(key.to_string(), value.map(str::to_string));
    }
    fn device(&self, action: &DeviceAction) -> Result<DeviceResult, HostError> {
        #[derive(serde::Deserialize)]
        struct Answer {
            ok: bool,
            #[serde(default)]
            error: String,
            #[serde(default)]
            percent: Option<u8>,
            #[serde(default)]
            restore: Option<String>,
        }
        let json = serde_json::to_string(action).map_err(|e| HostError::Failed(e.to_string()))?;
        let answer: Answer = serde_json::from_str(&self.0.device(json)).map_err(|e| HostError::Failed(e.to_string()))?;
        if answer.ok {
            return Ok(DeviceResult { percent: answer.percent, restore: answer.restore });
        }
        Err(match answer.error.as_str() {
            "denied" => HostError::Denied,
            "missing" => HostError::Unavailable,
            other => HostError::Failed(other.to_string()),
        })
    }
    fn restore(&self, token: &str) -> Result<(), HostError> {
        self.0.restore(token.to_string()).then_some(()).ok_or(HostError::Unavailable)
    }
    fn now_playing(&self) -> Result<Option<NowPlaying>, HostError> {
        let json = self.0.now_playing().ok_or(HostError::Unavailable)?;
        Ok(serde_json::from_str::<NowPlaying>(&json).ok().filter(|p| !p.title.is_empty()))
    }
    fn notifications(&self, from: &str) -> Result<Vec<Notice>, HostError> {
        let json = self.0.notifications(from.to_string()).ok_or(HostError::Denied)?;
        serde_json::from_str(&json).map_err(|e| HostError::Failed(e.to_string()))
    }
    fn reply_to(&self, key: &str, message: &str) -> Result<(), HostError> {
        self.0.reply_to(key.to_string(), message.to_string()).then_some(()).ok_or(HostError::Unavailable)
    }
    fn task_lists(&self) -> Result<Vec<ExternalList>, HostError> {
        let json = self.0.task_lists().ok_or(HostError::Unavailable)?;
        serde_json::from_str(&json).map_err(|e| HostError::Failed(e.to_string()))
    }
    fn create_task(&self, task: &ExternalTask) -> Result<String, HostError> {
        let json = serde_json::to_string(task).map_err(|e| HostError::Failed(e.to_string()))?;
        self.0.create_task(json).ok_or(HostError::Unavailable)
    }
    fn create_event(&self, event: &ExternalEvent) -> Result<String, HostError> {
        let json = serde_json::to_string(event).map_err(|e| HostError::Failed(e.to_string()))?;
        self.0.create_event(json).ok_or(HostError::Unavailable)
    }
}

impl Store for Bridge {
    fn all(&self, kind: Option<EntryKind>) -> Vec<Entry> {
        let kind = kind.and_then(|k| serde_json::to_value(k).ok()).and_then(|v| v.as_str().map(str::to_string));
        serde_json::from_str(&self.0.entries(kind)).unwrap_or_default()
    }
    fn get(&self, id: &str) -> Option<Entry> {
        serde_json::from_str(&self.0.entry(id.to_string())?).ok()
    }
    fn put(&self, entry: Entry) {
        if let Ok(json) = serde_json::to_string(&entry) {
            self.0.put_entry(json);
        }
    }
    fn delete(&self, id: &str) -> bool {
        self.0.delete_entry(id.to_string())
    }
}

/// The trained network, owned by the core. Loaded on the first sentence that needs it and released
/// when the app says the assistant has been idle, so it costs no memory while Iris is not used.
#[derive(Default)]
struct BrainSlot {
    place: Mutex<Option<(PathBuf, PathBuf)>>,
    brain: Mutex<Option<Arc<iris_brain::Brain>>>,
    error: Mutex<Option<String>>,
}

impl BrainSlot {
    fn get(&self) -> Option<Arc<iris_brain::Brain>> {
        let mut brain = self.brain.lock().unwrap();
        if let Some(b) = brain.as_ref() {
            return Some(b.clone());
        }
        let (dir, library) = self.place.lock().unwrap().clone()?;
        match iris_brain::Brain::load_with(&dir, &library) {
            Ok(b) => {
                let b = Arc::new(b);
                *brain = Some(b.clone());
                *self.error.lock().unwrap() = None;
                Some(b)
            }
            Err(e) => {
                *self.error.lock().unwrap() = Some(e.0);
                None
            }
        }
    }
}

struct BrainClassifier(Arc<BrainSlot>);

impl Classifier for BrainClassifier {
    fn classify(&self, text: &str, lang: &str) -> Vec<Prediction> {
        self.classify_with(text, lang, &iris_core::ConversationContext::default())
    }

    fn classify_with(&self, text: &str, lang: &str, context: &iris_core::ConversationContext) -> Vec<Prediction> {
        self.0.get().map(|b| b.classify_with(text, lang, context)).unwrap_or_default()
    }
}

/// The conversation as the app tells the network about it (the fields of `iris_brain::Context`), and its language.
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct ContextJson {
    last: String,
    last2: String,
    shown: String,
    titles: Vec<String>,
    focus: Option<i32>,
    has: Vec<String>,
    age: i32,
    expect: String,
    slot: String,
    lang: String,
}

/// The assistant. One per app.
#[derive(uniffi::Object)]
pub struct IrisCore {
    engine: Mutex<Engine>,
    brain: Arc<BrainSlot>,
    phone: Arc<dyn Phone>,
    agent: agent::AgentSlot,
    history: Mutex<Option<Arc<History>>>,
}

/// Not part of the app's interface: for tests in Rust.
impl IrisCore {
    /// Adds a skill, or one in place of a built-in one when it has the same id and a higher priority.
    pub fn add_skill(&self, skill: Box<dyn iris_core::Skill>) -> Result<(), iris_core::SkillError> {
        self.engine.lock().unwrap().register(skill)
    }
}

#[uniffi::export]
impl IrisCore {
    #[uniffi::constructor]
    pub fn new(phone: Box<dyn Phone>) -> Arc<Self> {
        let phone: Arc<dyn Phone> = Arc::from(phone);
        let mut engine = iris_skills::engine(Arc::new(Bridge(phone.clone())), Arc::new(Bridge(phone.clone()))).expect("built-in skills are valid");
        let brain = Arc::new(BrainSlot::default());
        engine.set_classifier(Box::new(BrainClassifier(brain.clone())));
        Arc::new(Self { engine: Mutex::new(engine), brain, phone, agent: agent::AgentSlot::default(), history: Mutex::default() })
    }

    /// Where the network is: a directory with `brain.onnx`, `meta.txt` and `pieces.tsv`, and the ONNX
    /// Runtime library (on Android its file name, `libonnxruntime.so`, is enough). Nothing is loaded yet.
    pub fn set_brain(&self, dir: String, library: String) {
        *self.brain.place.lock().unwrap() = Some((PathBuf::from(dir), PathBuf::from(library)));
        *self.brain.brain.lock().unwrap() = None;
    }

    /// The notes and lists of this workspace are the assistant's from now on: the actions that need one are on offer, and
    /// "undo" takes back what they change there too. Call it once, before the first request.
    ///
    /// Steps that the last run of the app left open are ended here, once per process; they can still be taken back.
    pub fn set_workspace(&self, workspace: Arc<Workspace>) {
        // an open step is in nobody's way: whatever keeps it from being ended, the next start tries again
        let _ = workspace.store.end_orphans();
        let now = self.phone.now_ms();
        iris_skills::open_workspace(&mut self.engine.lock().unwrap(), workspace.store.clone(), now).expect("built-in skills are valid");
        self.agent.set_workspace(workspace.store.clone());
    }

    /// The app shows drafts and asks about them. From now on the model does larger changes of the notes in one, and at the
    /// end of its answer `open` has a question about it: `draft` is there, and `spoken` says what a yes does. Without this
    /// call everything is changed at once. Call it once, after [`Self::set_workspace`]; it waits for a running turn.
    ///
    /// A draft that waits from before a restart is among `agent_open` afterwards, its words in the language `lang`.
    pub fn show_drafts(&self, lang: String) {
        self.agent.show_drafts(&self.engine, self.phone.now_ms(), &lang);
    }

    /// Where the conversations are kept: a turn of the agent that names its message (`said`) reads from it what was
    /// said before.
    pub fn set_history(&self, history: Arc<History>) {
        *self.history.lock().unwrap_or_else(PoisonError::into_inner) = Some(history);
    }

    /// The running conversation began at `at_ms` (milliseconds since 1970): "undo" does not reach back further. For whatever
    /// answers without the model; a turn of the agent brings the same as `began_at`. Call it before each
    /// `process`, and not before [`Self::set_workspace`], which begins anew. It waits for the engine.
    pub fn conversation_began(&self, at_ms: i64) {
        self.engine.lock().unwrap().conversation_began(at_ms);
    }

    /// Loads the network now (when the assistant opens), so the first sentence does not wait. False when it cannot be loaded.
    pub fn warm_up(&self) -> bool {
        self.brain.get().is_some()
    }

    /// Frees the network's memory; the next sentence loads it again.
    pub fn release_brain(&self) {
        *self.brain.brain.lock().unwrap() = None;
    }

    pub fn brain_loaded(&self) -> bool {
        self.brain.brain.lock().unwrap().is_some()
    }

    /// Why the network could not be loaded the last time, if it could not.
    pub fn brain_error(&self) -> Option<String> {
        self.brain.error.lock().unwrap().clone()
    }

    /// What the network makes of a sentence in its conversation (JSON of `iris_brain::Context`):
    /// JSON `{"acts": [{"label","p"}] (three, likeliest first), "heads": {"name": {"label","p"}}, "rules_out"}`.
    /// A battery question has `attr` from the sentence: `length` when it asks for the time, else `none`.
    /// `rules_out`: the sentence (in the language `lang`), taken for the first act, names what is not meant ("nicht die
    /// erste", "Bitte nicht nach Köln"). The network does not hear that, so the app never carries out such a sentence.
    /// `None` when the network cannot be loaded or run.
    pub fn understand(&self, text: String, context: String) -> Option<String> {
        let c: ContextJson = serde_json::from_str(&context).unwrap_or_default();
        let ctx = iris_brain::Context { last: c.last, last2: c.last2, shown: c.shown, titles: c.titles, focus: c.focus.unwrap_or(-1), has: c.has, age: c.age, expect: c.expect, slot: c.slot };
        let brain = self.brain.get()?;
        match brain.understand(&ctx, &text) {
            Ok(u) => {
                let rules_out = u.acts.first().is_some_and(|act| self.engine.lock().unwrap().rules_out(&act.label, &text, &c.lang, &ctx.slot));
                understanding::json(u, &text, rules_out)
            }
            Err(e) => {
                *self.brain.error.lock().unwrap() = Some(e.0);
                None
            }
        }
    }

    /// Answers one utterance. Returns a reply as JSON: `kind` ("done", "question", "failed",
    /// "unhandled"), `text`, `speech`, `card`, `skill`, `intent`.
    pub fn process(&self, text: String, lang: String) -> String {
        let reply = self.engine.lock().unwrap().process(&text, &lang);
        serde_json::to_string(&reply).unwrap_or_default()
    }

    /// Who carries the requests to the language model. Without it every request to the model fails with `network`.
    pub fn set_http(&self, http: Box<dyn Http>) {
        *self.agent.http.lock().unwrap() = Some(Arc::new(agent::HttpBridge(Arc::from(http))));
    }

    /// One request of the user, with the router's settings (docs/adr/0007). Blocks while the model is asked: call it
    /// off the main thread. `request` is JSON:
    /// `{"turn","text","lang","online","settings":{"mode","model","thinking"},"options":{"deny_data_collection","max_tokens"},
    /// "memory","said","history":[{"role","content","informed"}],"privacy":{"contacts","places"},
    /// "persona":{"id","address","dials":{"<id>":<step>}},"began_at","spoken"}` (`privacy` only when names are to be hidden from the
    /// model); `began_at` (milliseconds since 1970, can be missing) is when the conversation began: "undo" does not reach
    /// back further. `spoken` (false when missing): the user speaks and the answer is read aloud, so it is brief
    /// and passes over talk that was not meant for Iris ([`Self::agent_heard`]). `mode` is `local`, `balanced`, `ai_first`, `mostly_ai` or `only_ai`. `model` is
    /// `{"provider":{"kind":"open_router"|"venice"|"custom","base_url"},"model","thinks","levels"}`, or null while the user
    /// has none (the request stays local, reason `no_model`). `thinks` (it can think, and that can be switched off) and
    /// `levels` (`["low","medium"]`) are `reasoning` and `effort_options` of `VeniceConnection::catalog`; missing: it cannot.
    /// `thinking` is `auto`, `off`, `on` (as the model does it by itself) or a level: docs/AI_INTEGRATION.md, "Thinking".
    /// `turn` is any name the app gives this call; its events carry it (`Phone::agent_event`).
    /// A field that `settings`, its `model` or `options` does not know fails the request with `protocol`.
    ///
    /// With a history ([`Self::set_history`]) the app sends `said`, the `place` that [`History::apply`] answered for this
    /// message, in place of `history`: the core reads there what was said before in its conversation, and notes with whom
    /// it was held. `history_marks` in a result names what the app noted about the answers that were read for this request
    /// (the budget may send fewer). `provider` in a result is who was asked: it goes into `answered`.
    ///
    /// Answers JSON with `kind`:
    /// - `local`: the local brain answers; the app calls `process`. `offline`: because the model cannot be reached
    ///   (the user is told).
    /// - `answer`: `text` (the model's answer), `truncated`, `expects_reply` (it ends with a question: the microphone may
    ///   open again; it never means a yes to anything).
    /// - `confirm`: the model wants an action the user must say yes to. The question is built from these fields: `id` (of
    ///   this confirmation, for `agent_confirm`), `action` (such as `notification.reply`), `args` (they name the real
    ///   recipient or entry, with what tells it from others), `risk` (`send`, `delete`, `pay`, or `act` where it asks for
    ///   another reason), `asked` (Iris's last words were this question), `opened_at` (milliseconds since 1970, when it
    ///   was asked first). Only when there is something to say: `consent` (the online service the yes also agrees to; the question
    ///   names it), `yes_text` (a sentence that agrees, shown as it is; there whenever the yes must name the action),
    ///   `needs_named` (the user agreed without naming it), `confirmed` (ticked, carried out after the running turn), and for
    ///   the question about a draft `draft` (`{"id","revision","step"}`, `step` being what `Workspace.undo` takes back after
    ///   a yes) and `spoken` (what a yes does, to say aloud).
    /// - `decided`: only from `agent_confirm`, about a draft. `done` has what came of it; no model was asked.
    /// - `stopped`: the user stopped the turn (`agent_stop`). `text`: how far it got, in the model's words. Missing when
    ///   nothing was changed, when the model could not be reached for it or the user stopped that too; the app then says
    ///   from `done` what was carried out. Missing as well when the stop gave up a draft (`abandoned`).
    /// - `failed`: `error` (a stable code: `authentication`, `credits`, `rate_limit`, `network`, `cancelled`, `model`,
    ///   `provider`, `protocol`, `limit`, `steps`) and `fallback` (`local`: the app calls `process`;
    ///   `local_with_notice`: also tells the user the model could not be reached; `error`: tells the user). `unheard`: the
    ///   sentences of `agent_interject` that nobody answered, only when there are any; the app sends them as a new request.
    ///
    /// Except for `local` it carries `informed`: the answer may repeat what was looked up and so words of others. The app
    /// gives it back with the answer in `history`; missing there, it counts as true (docs/AI_INTEGRATION.md, "The loop").
    /// It also carries `done` (the actions carried out, `[{"id","risk","args","result"}]`), `replies` (what
    /// the core's skills said, same JSON as `process`, with their cards: one for each of their actions that this call
    /// carried out with `ok`, in the order of `done`), `model`, `reasoning` (how much it was told to think: `off`, `on` or a
    /// level; missing when it cannot), `unknown_level` (only when the fixed level is none of the model's; it did not think
    /// then), and always `difficulty` and `reason` (a stable code for the log); `persona_fallback` (`[{"what","id"}]`, what
    /// of the request's `persona` no longer exists and stood on its default: `what` is `persona`, `address`, `dial` or `step`,
    /// `id` the pack or the dial) and `guidance_left_out` (ids of modules whose guidance had no
    /// room, for the log) only when there are any; `abandoned` (`{"back","missing"}`) when the turn gave up a draft
    /// (docs/AI_INTEGRATION.md, "Drafts").
    ///
    /// `usage` is what this call asked the model, and `rounds` is 0 when it asked nothing: `rounds`, `input` and `output`
    /// (tokens), `cached` (how much of `input` came from the provider's cache), `cost_usd`, `unknown_rounds` (rounds the
    /// provider named no tokens for; the sums are without them) and `parts` (estimated tokens of `character`, `guidance`,
    /// `memory`, `history`, `tools`, `results`, `other`). A number nobody named is missing, never 0. The rounds before a
    /// question stand in the result with the question and not again in that of the answer, so the app adds up all results.
    ///
    /// **Every result has `open`**: all confirmations that wait for the user, in the form of `confirm`, oldest first. A
    /// new request leaves them open. The model says whether the user's words answer one, and the core checks that before
    /// anything happens (docs/AI_INTEGRATION.md, "Open confirmations"); so the app sends every sentence here and judges
    /// none itself. A request waits for the turn before it and for a tick.
    pub fn agent_turn(&self, request: String) -> String {
        let history = self.history.lock().unwrap_or_else(PoisonError::into_inner).clone();
        self.agent.turn(&self.engine, &self.phone, history.as_deref(), &request)
    }

    /// The user ticked (`yes`) or dismissed the confirmation `id`. The turn that asked goes on, and the result is like
    /// that of `agent_turn`. Blocks while the model is asked. The events carry `turn`, the app's name for this call.
    ///
    /// Both count at once, also while a turn runs: a ticked action is carried out right after that turn, exactly as it
    /// was shown and once; a dismissed one never. When nothing happens the result is `failed` without `fallback`:
    /// `not_found` (carried out, closed or unknown), `expired` (more than ten minutes old) or `already_confirmed` (a no
    /// after the tick).
    pub fn agent_confirm(&self, id: String, yes: bool, turn: String) -> String {
        self.agent.confirm(&self.engine, &self.phone, &id, yes, &turn)
    }

    /// The user says `text` while `agent_turn` or `agent_confirm` runs under the name `turn`. What it became:
    /// [`Interjection`].
    ///
    /// Never waits. May be called at any time and from any thread, also from `Phone::agent_event`.
    pub fn agent_interject(&self, turn: String, text: String) -> Interjection {
        self.agent.interject(&turn, &text).into()
    }

    /// The user stops the call `turn`. An action that changes something is finished, and nothing begins after it. Nobody
    /// waits for lookups that still run: the app ends them, as well as a request to the model that has brought nothing yet
    /// (`Http`); `HttpSink::chunk` answers false. The result is `stopped`. A second stop also ends the sentence in which
    /// the model says how far it got. False: the call is over.
    ///
    /// It agrees to nothing: open confirmations stay open, also one that was ticked and not carried out yet. Never waits,
    /// like `agent_interject`.
    pub fn agent_stop(&self, turn: String) -> bool {
        self.agent.stop(&turn)
    }

    /// Closes the confirmation `id` without an answer of the model: `{"kind":"cancelled","open":[...]}`, or `failed` as
    /// for `agent_confirm`. A draft is discarded with it, and `result` has what came of that. Counts at once and never waits
    /// for a turn.
    pub fn agent_cancel(&self, id: String) -> String {
        self.agent.cancel(self.phone.as_ref(), &id)
    }

    /// The confirmations that wait for the user, as JSON list like `open` in the result of `agent_turn`. Never waits.
    pub fn agent_open(&self) -> String {
        serde_json::to_string(&self.agent.open(self.phone.as_ref())).unwrap_or_default()
    }

    /// The user dismissed the question the core waits on: it is dropped, and only it. Entries that exist stay.
    /// Returns whether a question was open.
    pub fn cancel_question(&self) -> bool {
        self.engine.lock().unwrap().cancel_question()
    }

    /// Whether a skill is waiting for an answer: the microphone should open again.
    pub fn awaits_answer(&self) -> bool {
        self.engine.lock().unwrap().has_question()
    }

    /// The app rang a reminder with its own scheduler (repeats and "done" are the app's business):
    /// the core remembers it, so "erinnere mich in 10 Minuten nochmal" means this one.
    pub fn rang(&self, id: String) {
        self.engine.lock().unwrap().rang(&id);
    }

    /// A reminder or timer went off and the core should plan what comes next.
    pub fn fired(&self, id: String) {
        self.engine.lock().unwrap().fired(&id);
    }

    /// The app answered the last sentence itself: "say that again" and "do that again" are no longer the core's. After an
    /// answer or a question of the model the core knows that itself.
    pub fn answered_elsewhere(&self) {
        self.engine.lock().unwrap().answered_elsewhere();
    }

    /// The app carried out an action itself, without the core: "undo" means this from now on and names it, instead of
    /// taking back what came before. Only for what changed something, or may have when the app cannot tell. `action` is the
    /// action's id, such as `call.start`; `args`, a JSON object, are the arguments that tell it from others, as in a tool
    /// call. False when they are no object; the action counts all the same.
    /// Not for the main thread: it waits for a running answer, and for the file when something else keeps it locked.
    pub fn acted_elsewhere(&self, action: String, args: String) -> bool {
        let args = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&args);
        self.engine.lock().unwrap().did_alone(&action, args.as_ref().unwrap_or(&Default::default()));
        args.is_ok()
    }

    pub fn languages(&self) -> Vec<String> {
        self.engine.lock().unwrap().languages()
    }
}
