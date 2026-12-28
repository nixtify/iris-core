//! A session with a workspace, for the tests of "undo", with the real tools. Invented examples; now is Wednesday,
//! 2026-11-18, 14:00 in Berlin.
#![allow(dead_code)]

use iris_cli::{FakeHost, Session};
use iris_core::actions::{registry, Checked};
use iris_core::{Card, Host, StepId};
use iris_store::notes;
use iris_store::short::Ids;
use iris_store::tags;
use iris_store::workspace::{Origin, Table};
use iris_store::Workspace;
use jiff::Zoned;
use serde_json::{json, Value};
use std::sync::Arc;

pub const MINUTE: i64 = 60_000;

pub struct Room {
    pub s: Session,
    pub ws: Arc<Workspace>,
}

pub fn room_over(s: Session, ws: Arc<Workspace>) -> Room {
    let mut s = s;
    let began = s.host.now_ms();
    iris_skills::open_workspace(&mut s.engine, ws.clone(), began).unwrap();
    s.workspace = ws.clone();
    Room { s, ws }
}

pub fn room() -> Room {
    let now: Zoned = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    let s = Session::new(now.timestamp().as_millisecond(), "Europe/Berlin", "de");
    let clock: Arc<FakeHost> = s.host.clone();
    let ws = Workspace::in_memory().unwrap().with_clock(move || clock.now_ms());
    room_over(s, Arc::new(ws))
}

impl Room {
    pub fn step(&mut self) -> StepId {
        self.s.engine.begin_step()
    }

    fn checked(&self, action: &str, mut args: Value) -> Checked {
        args["type"] = json!(action);
        let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
        let now = jiff::Timestamp::from_millisecond(self.s.host.now_ms()).unwrap().in_tz("Europe/Berlin").unwrap();
        registry().check(&args, &all, &now).unwrap_or_else(|e| panic!("not valid: {args}: {e:?}"))
    }

    pub fn act(&mut self, step: StepId, action: &str, args: Value) -> Value {
        let checked = self.checked(action, args);
        self.s.engine.within(step, |engine| engine.execute_checked(&checked, "de", true)).tool_result()
    }

    /// One request that makes one call, which nobody is asked about.
    pub fn call(&mut self, action: &str, args: Value) -> Value {
        let checked = self.checked(action, args);
        self.does(&checked)
    }

    /// The card of such a call: its title, and what it draws, each as (title, open).
    pub fn drawn(&mut self, action: &str, args: Value) -> Option<(String, Vec<(String, bool)>)> {
        let checked = self.checked(action, args);
        let step = self.step();
        match self.s.engine.within(step, |engine| engine.execute_checked(&checked, "de", true)).card? {
            Card::Entries { title, items } => Some((title, items.into_iter().map(|item| (item.title, item.pending)).collect())),
            Card::Timer { .. } => None,
        }
    }

    /// Looks up what a call is about, before the question; what the model gets when there is nothing to ask.
    pub fn asks(&mut self, action: &str, args: Value) -> Result<Checked, Value> {
        let checked = self.checked(action, args);
        self.s.engine.resolve(checked, "de").map_err(|reply| reply.tool_result())
    }

    /// The same after a yes, in a step of its own.
    pub fn does(&mut self, action: &Checked) -> Value {
        let step = self.step();
        let result = self.s.engine.within(step, |engine| engine.execute_checked(action, "de", true)).tool_result();
        self.s.engine.settle(&[]);
        result
    }

    pub fn note(&mut self, step: StepId, title: &str) -> Value {
        self.act(step, "note.create", json!({"title": title}))
    }

    /// Puts a tag on the note called `title`.
    pub fn tag(&mut self, step: StepId, title: &str, tag: &str) {
        let id = self.id(title);
        assert_eq!(self.act(step, "note.tag", json!({"id": id, "add": [tag]}))["ok"], true);
    }

    /// What the model calls the note.
    pub fn id(&self, title: &str) -> String {
        let id = |r: &iris_store::workspace::Reader| {
            let note = notes::all(r)?.into_iter().find(|(n, _)| n.title == title).expect("the note is there").0;
            Ok(Ids::of(r, Table::Note)?.short(&note.id).to_string())
        };
        self.ws.try_read(id).unwrap()
    }

    /// What the model calls the item.
    pub fn item(&self, title: &str) -> String {
        let item = iris_cli::lists::all(&self.ws).into_iter().find(|item| item.line.item.content.title == title).unwrap_or_else(|| panic!("no item {title}"));
        self.ws.try_read(|r| Ok(Ids::of(r, Table::Task)?.short(&item.line.item.id).to_string())).unwrap()
    }

    /// The items of all lists, each as (list, title, open).
    pub fn items(&self) -> Vec<(String, String, bool)> {
        iris_cli::lists::all(&self.ws).into_iter().map(|item| (item.list, item.line.item.content.title, item.line.item.completed_at.is_none())).collect()
    }

    pub fn rename_tag(&mut self, step: StepId, tag: &str, name: &str) {
        assert_eq!(self.act(step, "tag.rename", json!({"tag": tag, "name": name}))["ok"], true);
    }

    pub fn timer(&mut self, step: StepId, label: &str) {
        assert_eq!(self.act(step, "timer.set", json!({"seconds": 3600, "label": label}))["ok"], true);
    }

    pub fn undo(&mut self) -> Value {
        let step = self.step();
        let result = self.act(step, "entry.undo", json!({}));
        self.s.engine.settle(&[]);
        result
    }

    pub fn notes(&self) -> Vec<String> {
        let mut titles: Vec<String> = self.ws.try_read(notes::all).unwrap().into_iter().map(|(note, _)| note.title).collect();
        titles.sort();
        titles
    }

    pub fn timers(&self) -> Vec<String> {
        self.s.engine.store().all(None).into_iter().map(|e| e.title).collect()
    }

    pub fn later(&self, ms: i64) {
        self.s.host.0.lock().unwrap().now_ms += ms;
    }

    /// The person changes something on the screen.
    pub fn by_hand(&self, f: impl FnOnce(&mut iris_store::workspace::Edit) -> iris_store::refusal::Result<()>) {
        let step = self.ws.begin_step(Origin::User, None, "").unwrap();
        self.ws.try_edit(&step, f).unwrap();
        self.ws.end_step(&step).unwrap();
    }

    pub fn delete_tag(&self, name: &str) {
        self.by_hand(|e| {
            let tag = tags::find(e, name)?.expect("the tag is there");
            tags::delete(e, &tag.id)
        });
    }
}

pub fn names(undone: &Value) -> Vec<(&str, &str, &str)> {
    fn field<'a>(e: &'a Value, name: &str) -> &'a str {
        e[name].as_str().unwrap()
    }
    undone["undone"].as_array().unwrap_or_else(|| panic!("{undone}")).iter().map(|e| (field(e, "kind"), field(e, "title"), field(e, "was"))).collect()
}

pub fn call(r: &mut Room, step: StepId) {
    r.s.engine.did(step, "call.start", json!({"contact": "Alex"}).as_object().unwrap());
}

/// The app starts anew with the same data, in the same conversation.
pub fn restarted(r: Room) -> Room {
    let Room { s, ws } = r;
    let mut r = room_over(Session::with_store(s.host.now_ms(), "Europe/Berlin", "de", s.store.clone()), ws);
    r.s.engine.conversation_began(0);
    r
}
