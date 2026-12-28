//! The fake phone and the fake model of the agent tests. The sentences are invented examples.
#![allow(dead_code)]

pub mod studio;

use iris_ffi::{Http, HttpRequest, HttpResponse, HttpSink, IrisCore, Phone, Workspace};
use iris_store::lists::{contents, item, list, Content, Sort, Target};
use iris_store::refusal::Result;
use iris_store::short::Ids;
use iris_store::workspace::{Edit, Origin, Table};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// 2026-11-18 14:00 in Berlin.
pub const NOW: i64 = 1_795_006_800_000;

/// Answers `Phone::call` or `Phone::prepare` in place of the fixed answer.
pub type OnCall = Arc<dyn Fn(&str, &Value) -> Value + Send + Sync>;
/// Does something when `Phone::agent_event` comes.
pub type OnEvent = Arc<dyn Fn(&Value) + Send + Sync>;
/// The model's reply to the messages of a request, with the HTTP status.
pub type Model = Arc<dyn Fn(&[Value]) -> (u16, Value) + Send + Sync>;

#[derive(Default)]
pub struct World {
    /// Every capability is there (the tool examples); otherwise only schedule (alerts ring, on time), notifications
    /// and school.
    pub every_capability: bool,
    /// Capabilities the phone says it lacks, whatever else holds.
    pub missing: Vec<&'static str>,
    /// The phone plans no alert: `schedule` answers false.
    pub refuses_alerts: bool,
    pub entries: Vec<Value>,
    /// What the core has the phone keep (`Host::keep`), by key.
    pub kept: std::collections::BTreeMap<String, String>,
    pub calls: Vec<(String, Value)>,
    /// The `consent` of each of `calls`.
    pub consents: Vec<Option<String>>,
    pub on_call: Option<OnCall>,
    pub on_prepare: Option<OnCall>,
    /// The notifications of other apps, as `Phone::notifications` gives them.
    pub notices: Vec<Value>,
    pub next_alarm: Option<i64>,
    /// `next_app` of `Phone::alarm_state`: the clock app when empty.
    pub next_app: &'static str,
    pub ringing: bool,
    /// Answers `Phone::alarm_state` in place of the three fields above.
    pub alarm_state: Option<&'static str>,
    /// How long after `NOW` it is, in milliseconds.
    pub later: i64,
    /// What `device` was asked to do.
    pub device: Vec<Value>,
    pub replies: Vec<(String, String)>,
    pub requests: Vec<Value>,
    pub answers: VecDeque<(u16, Value)>,
    /// Answers in place of `answers`.
    pub model: Option<Model>,
    /// The model streams its answers as server-sent events, word by word; otherwise as one JSON body.
    pub sse: bool,
    /// What `agent_event` reported, in order.
    pub events: Vec<Value>,
    /// What the app does at an event, after it has noted it.
    pub on_event: Option<OnEvent>,
    /// The app throws an exception at every event, after it has noted it.
    pub fails_at_events: bool,
}

/// A chat completion as the event stream a provider sends: the text word by word, each tool call whole.
fn events(body: &Value) -> String {
    let message = &body["choices"][0]["message"];
    let mut out = String::new();
    let mut push = |delta: Value| out.push_str(&format!("data: {}\n\n", json!({"choices": [{"index": 0, "delta": delta}]})));
    if let Some(text) = message["content"].as_str() {
        for (i, word) in text.split(' ').enumerate() {
            push(json!({"content": if i == 0 { word.to_string() } else { format!(" {word}") }}));
        }
    }
    for (i, call) in message["tool_calls"].as_array().into_iter().flatten().enumerate() {
        push(json!({"tool_calls": [{"index": i, "id": call["id"], "function": call["function"]}]}));
    }
    if body.get("usage").is_some() {
        out.push_str(&format!("data: {}\n\n", json!({"choices": [], "usage": body["usage"], "cost": body["cost"]})));
    }
    out + "data: [DONE]\n\n"
}

#[derive(Clone, Default)]
pub struct Fake(pub Arc<Mutex<World>>);

impl Fake {
    /// Lets `answer` answer the phone's own actions. It runs without the world's lock, so calls can overlap in it.
    pub fn on_call(&self, answer: impl Fn(&str, &Value) -> Value + Send + Sync + 'static) {
        self.0.lock().unwrap().on_call = Some(Arc::new(answer));
    }

    /// Lets `answer` say what `Phone::prepare` does.
    pub fn on_prepare(&self, answer: impl Fn(&str, &Value) -> Value + Send + Sync + 'static) {
        self.0.lock().unwrap().on_prepare = Some(Arc::new(answer));
    }

    /// Lets `reply` be the model. It runs without the world's lock, so another thread can tick while the model thinks.
    pub fn model(&self, reply: impl Fn(&[Value]) -> (u16, Value) + Send + Sync + 'static) {
        self.0.lock().unwrap().model = Some(Arc::new(reply));
    }

    /// What the model answers next, one after the other.
    pub fn replies(&self, replies: Vec<Value>) {
        self.0.lock().unwrap().answers = replies.into_iter().map(|r| (200, r)).collect();
    }

    /// The texts of the `say` events in this state.
    pub fn said(&self, state: &str) -> Vec<String> {
        let w = self.0.lock().unwrap();
        w.events.iter().filter(|e| e["kind"] == "say" && e["state"] == state).map(|e| e["text"].as_str().unwrap().to_string()).collect()
    }

    /// Asks the model.
    fn complete(&self, request: &HttpRequest) -> (u16, Value) {
        let (messages, model) = {
            let mut w = self.0.lock().unwrap();
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            let messages = body["messages"].as_array().cloned().unwrap_or_default();
            w.requests.push(body);
            (messages, w.model.clone())
        };
        match model {
            Some(model) => model(&messages),
            None => self.0.lock().unwrap().answers.pop_front().unwrap_or((0, Value::Null)),
        }
    }

    fn can(&self) -> bool {
        self.0.lock().unwrap().every_capability
    }
}

impl Phone for Fake {
    fn now_ms(&self) -> i64 {
        NOW + self.0.lock().unwrap().later
    }
    fn zone(&self) -> String {
        "Europe/Berlin".into()
    }
    fn setting(&self, key: String) -> Option<String> {
        self.0.lock().unwrap().kept.get(&key).cloned()
    }
    fn schedule(&self, _entry: String) -> bool {
        !self.0.lock().unwrap().refuses_alerts
    }
    fn unschedule(&self, _id: String) {}
    fn agent_event(&self, event: String) {
        let event: Value = serde_json::from_str(&event).unwrap();
        let (fails, does) = {
            let mut w = self.0.lock().unwrap();
            w.events.push(event.clone());
            (w.fails_at_events, w.on_event.clone())
        };
        if let Some(does) = does {
            does(&event);
        }
        assert!(!fails, "an exception of the app");
    }
    fn has_capability(&self, name: String) -> bool {
        if self.0.lock().unwrap().missing.contains(&name.as_str()) {
            return false;
        }
        self.can() || matches!(name.as_str(), "schedule" | "ring_timer" | "ring_reminder" | "ring_exact" | "notifications" | "school")
    }
    fn prepare(&self, action: String, args: String) -> String {
        let on_prepare = self.0.lock().unwrap().on_prepare.clone();
        match on_prepare {
            Some(answer) => answer(&action, &serde_json::from_str(&args).unwrap()),
            None => json!({"ask": action == "favorite.run"}),
        }
        .to_string()
    }
    fn call(&self, action: String, args: String, consent: Option<String>) -> String {
        let args: Value = serde_json::from_str(&args).unwrap();
        let on_call = {
            let mut w = self.0.lock().unwrap();
            w.calls.push((action.clone(), args.clone()));
            w.consents.push(consent);
            w.on_call.clone()
        };
        if let Some(answer) = on_call {
            return answer(&action, &args).to_string();
        }
        json!({"ok": true, "lessons": [{"time": "08:00", "subject": "Mathe"}]}).to_string()
    }
    // a phone that has every capability also does what they stand for
    fn task_lists(&self) -> Option<String> {
        None
    }
    fn create_task(&self, _task: String) -> Option<String> {
        self.can().then(|| "Privat".into())
    }
    fn create_event(&self, _event: String) -> Option<String> {
        self.can().then(|| "Privat".into())
    }
    fn set_alarm(&self, _alarm: String) -> Option<bool> {
        self.can().then_some(true)
    }
    fn alarm_state(&self) -> String {
        let w = self.0.lock().unwrap();
        let app = if w.next_app.is_empty() { "clock" } else { w.next_app };
        w.alarm_state.map_or_else(|| json!({"next": w.next_alarm, "next_app": app, "ringing": w.ringing}).to_string(), str::to_string)
    }
    fn show_alarms(&self) -> bool {
        self.can()
    }
    fn keep(&self, key: String, value: Option<String>) {
        let kept = &mut self.0.lock().unwrap().kept;
        match value {
            Some(value) => kept.insert(key, value),
            None => kept.remove(&key),
        };
    }
    fn device(&self, action: String) -> String {
        self.0.lock().unwrap().device.push(serde_json::from_str(&action).unwrap());
        if self.can() { json!({"ok": true}) } else { json!({"ok": false, "error": "missing"}) }.to_string()
    }
    fn restore(&self, _token: String) -> bool {
        false
    }
    fn now_playing(&self) -> Option<String> {
        self.can().then(|| json!({"title": "Kilometer 42"}).to_string())
    }
    // as the app does it: `from` is a part of the app's name or of the title
    fn notifications(&self, from: String) -> Option<String> {
        let from = from.to_lowercase();
        let fits = |n: &&Value| ["app", "title"].iter().any(|field| n[field].as_str().unwrap().to_lowercase().contains(&from));
        Some(json!(self.0.lock().unwrap().notices.iter().filter(fits).collect::<Vec<_>>()).to_string())
    }
    fn reply_to(&self, key: String, message: String) -> bool {
        let mut w = self.0.lock().unwrap();
        let there = w.notices.iter().any(|n| n["key"] == json!(key));
        if there {
            w.replies.push((key, message));
        }
        there
    }
    fn entries(&self, kind: Option<String>) -> String {
        let w = self.0.lock().unwrap();
        let list: Vec<&Value> = w.entries.iter().filter(|e| kind.as_ref().is_none_or(|k| e["kind"] == json!(k))).collect();
        serde_json::to_string(&list).unwrap()
    }
    fn entry(&self, id: String) -> Option<String> {
        self.0.lock().unwrap().entries.iter().find(|e| e["id"] == json!(id)).map(Value::to_string)
    }
    fn put_entry(&self, entry: String) {
        let entry: Value = serde_json::from_str(&entry).unwrap();
        let mut w = self.0.lock().unwrap();
        w.entries.retain(|e| e["id"] != entry["id"]);
        w.entries.push(entry);
    }
    fn delete_entry(&self, id: String) -> bool {
        let mut w = self.0.lock().unwrap();
        let before = w.entries.len();
        w.entries.retain(|e| e["id"] != json!(id));
        w.entries.len() < before
    }
}

impl Http for Fake {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        let (status, body) = self.complete(&request);
        HttpResponse { status, headers: Vec::new(), body: if body.is_null() { Vec::new() } else { body.to_string().into_bytes() } }
    }

    fn stream(&self, request: HttpRequest, sink: Arc<HttpSink>) -> HttpResponse {
        let (status, body) = self.complete(&request);
        let sse = self.0.lock().unwrap().sse;
        // the lock is free again: the sink shows text, and showing text goes to the phone
        let bytes = match (&body, sse && status == 200) {
            (Value::Null, _) => Vec::new(),
            (b, true) => events(b).into_bytes(),
            (b, false) => b.to_string().into_bytes(),
        };
        for piece in bytes.chunks(7) {
            if !sink.chunk(piece.to_vec()) {
                break;
            }
        }
        HttpResponse { status, headers: Vec::new(), body: Vec::new() }
    }
}

/// Gives the core a workspace with these lists and items on them.
pub fn with_lists(core: &IrisCore, lists: &[(&str, &[&str])]) -> Arc<Workspace> {
    let ws = Workspace::over(iris_store::Workspace::in_memory().unwrap().with_clock(|| NOW));
    by_hand(&ws, |e| {
        for (name, titles) in lists {
            let id = list::create(e, name, "", Sort::default())?;
            for title in *titles {
                item::create(e, Target::AboveSections(&id), &Content { title: title.to_string(), ..Content::default() })?;
            }
        }
        Ok(())
    });
    core.set_workspace(ws.clone());
    ws
}

/// The person changes something on the screen.
pub fn by_hand(ws: &Workspace, change: impl FnOnce(&mut Edit) -> Result<()>) {
    let store = ws.store();
    let step = store.begin_step(Origin::User, None, "").unwrap();
    store.try_edit(&step, change).unwrap();
    store.end_step(&step).unwrap();
}

/// What is open on the lists, as (list, section, title), in the order a person sees.
pub fn items(ws: &Workspace) -> Vec<(String, String, String)> {
    let all = ws.store().try_read(|r| {
        let mut all = Vec::new();
        for list in list::all(r)? {
            let listing = contents(r, &list.id, &jiff::tz::TimeZone::UTC, None)?;
            let blocks = std::iter::once((String::new(), listing.items)).chain(listing.sections.into_iter().map(|(section, lines)| (section.name, lines)));
            for (section, lines) in blocks {
                let open = lines.into_iter().filter(|line| line.item.completed_at.is_none());
                all.extend(open.map(|line| (list.name.clone(), section.clone(), line.item.content.title)));
            }
        }
        Ok(all)
    });
    all.unwrap()
}

/// The id of the item called `title` in the store, and what the model calls it.
pub fn item_id(ws: &Workspace, title: &str) -> (String, String) {
    let found = ws.store().try_read(|r| {
        let hit = iris_store::lists::hits(r, title)?.first.into_iter().find(|hit| hit.row.content.title == title);
        let id = hit.unwrap_or_else(|| panic!("no item {title}")).row.id;
        let short = Ids::of(r, Table::Task)?.short(&id).to_string();
        Ok((id, short))
    });
    found.unwrap()
}

/// A notification that can be answered.
pub fn notice(key: &str, app: &str, title: &str) -> Value {
    json!({"key": key, "app": app, "title": title, "text": "Wo bist du?", "can_reply": true})
}

pub fn calls(calls: &[(&str, Value)]) -> Value {
    let calls: Vec<Value> = calls
        .iter()
        .enumerate()
        .map(|(i, (name, args))| json!({"id": format!("c{i}"), "type": "function", "function": {"name": name, "arguments": args.to_string()}}))
        .collect();
    json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": calls}, "finish_reason": "tool_calls"}]})
}

pub fn text(t: &str) -> Value {
    json!({"choices": [{"message": {"role": "assistant", "content": t}, "finish_reason": "stop"}]})
}

pub fn setup(answers: Vec<(u16, Value)>) -> (Arc<IrisCore>, Fake) {
    setup_with(answers, false)
}

/// `every_capability`: the phone has everything a capability stands for, so every tool is on offer.
pub fn setup_with(answers: Vec<(u16, Value)>, every_capability: bool) -> (Arc<IrisCore>, Fake) {
    let fake = Fake::default();
    fake.0.lock().unwrap().answers = answers.into();
    fake.0.lock().unwrap().notices = vec![notice("k1", "Messenger", "Alex")];
    fake.0.lock().unwrap().every_capability = every_capability;
    let core = IrisCore::new(Box::new(fake.clone()));
    core.set_http(Box::new(fake.clone()));
    (core, fake)
}

/// `result` without its `usage`, which must say that no model was asked.
pub fn unasked(mut result: Value) -> Value {
    assert_eq!(result.as_object_mut().unwrap().remove("usage").unwrap_or_else(|| panic!("{result}"))["rounds"], 0);
    result
}

/// One request of the user in the mode "only AI"; `history` as the app gives it back.
pub fn say(core: &IrisCore, words: &str, history: &[Value]) -> Value {
    say_with(core, words, history, json!({}))
}

/// The same with the fields of `more` in the request.
pub fn say_with(core: &IrisCore, words: &str, history: &[Value], more: Value) -> Value {
    let mut request = json!({
        "text": words,
        "lang": "de",
        "online": true,
        "settings": {"mode": "only_ai", "model": {"provider": {"kind": "open_router"}, "model": "m"}, "thinking": "off"},
        "history": history,
    });
    request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    serde_json::from_str(&core.agent_turn(request.to_string())).unwrap()
}

/// The model says that the user agreed to the confirmation `id` and named `action`.
pub fn agrees(id: &Value, action: &str) -> Value {
    calls(&[("confirm_decide", json!({"id": id, "decision": "yes", "named": action}))])
}

/// The open confirmations as `agent_open` lists them.
pub fn open(core: &IrisCore) -> Vec<Value> {
    serde_json::from_str(&core.agent_open()).unwrap()
}

/// The user ticks (or dismisses) the confirmation `id`.
pub fn decide(core: &IrisCore, id: &str, yes: bool) -> Value {
    serde_json::from_str(&core.agent_confirm(id.to_string(), yes, String::new())).unwrap()
}

/// The user ticks (or dismisses) the one question that is open.
pub fn answer(core: &IrisCore, yes: bool) -> Value {
    let open = open(core);
    assert_eq!(open.len(), 1, "{open:?}");
    decide(core, open[0]["id"].as_str().unwrap(), yes)
}

/// The user says `text`, without anything said before.
pub fn turn(core: &IrisCore, text: &str) -> Value {
    say(core, text, &[])
}

/// The user ticks the one question that is open.
pub fn yes(core: &IrisCore) -> Value {
    answer(core, true)
}

/// The model makes the call `name` and then answers; the phone shows `notices`.
pub fn asked(name: &str, args: Value, notices: Vec<Value>) -> (Arc<IrisCore>, Fake) {
    let (core, fake) = setup_with(vec![(200, calls(&[(name, args)])), (200, text("Erledigt."))], true);
    fake.0.lock().unwrap().notices = notices;
    (core, fake)
}

/// The result of the last tool call as the model read it.
pub fn told(fake: &Fake) -> Value {
    let w = fake.0.lock().unwrap();
    let last = w.requests.last().unwrap()["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["role"], "tool", "{last}");
    serde_json::from_str(last["content"].as_str().unwrap()).unwrap()
}
