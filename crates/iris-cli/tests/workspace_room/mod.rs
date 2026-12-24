//! A session with a workspace, for the tests of "undo". The notes skill here is a stand-in that writes there; everything
//! else is the real thing. Invented examples; now is Wednesday, 2026-11-18, 14:00 in Berlin.
#![allow(dead_code)]

use iris_cli::{FakeHost, Session};
use iris_core::actions::{registry, Args};
use iris_core::{Cx, Host, Reply, Skill, StepId};
use iris_store::notes::{self, note};
use iris_store::tags::{self, Owner};
use iris_store::workspace::Origin;
use iris_store::Workspace;
use jiff::Zoned;
use serde_json::{json, Value};
use std::sync::Arc;

pub const MINUTE: i64 = 60_000;

/// `note.add` writes a note, with the tag after a `#`; `note.edit` tags one or renames a tag, and fails after having
/// written when it is told to.
pub struct Notes(pub Arc<Workspace>);

impl Skill for Notes {
    fn manifest(&self) -> &'static str {
        "id = \"notes\"\npriority = 1000\n[[intent]]\nid = \"write\""
    }

    fn language(&self, _code: &str) -> Option<&'static str> {
        Some("[[pattern]]\nintent = \"write\"\nre = \"^notiere milch$\"")
    }

    fn handle(&self, _intent: &str, cx: &mut Cx) -> Option<Reply> {
        let step = cx.workspace_step().unwrap();
        self.0.try_edit(&step, |e| note::create(e, None, "Milch", "")).unwrap();
        Some(Reply::done("Notiert."))
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        let (text, new_text) = (args.text("text").unwrap_or_default(), args.text("new_text").unwrap_or_default());
        let step = match cx.workspace_step() {
            Ok(step) => step,
            Err(refused) => return Some(Reply::failed("").with_error(refused.code, refused.data)),
        };
        let done = self.0.try_edit(&step, |e| match action {
            "note.add" => {
                let (title, tag) = text.split_once(" #").unwrap_or((text, ""));
                let id = note::create(e, None, title, "")?;
                if !tag.is_empty() {
                    tags::add(e, Owner::Note, &id, tag)?;
                }
                Ok(())
            }
            "note.show" => Ok(()),
            _ if text.starts_with('#') => {
                let tag = tags::find(e, &text[1..])?.expect("the tag is there");
                tags::rename(e, &tag.id, new_text)
            }
            _ => {
                let id = notes::all(e)?.into_iter().find(|(n, _)| n.title == text).expect("the note is there").0.id;
                tags::add(e, Owner::Note, &id, new_text).map(drop)
            }
        });
        done.expect("the stand-in writes what fits");
        Some(if text == "kaputt" { Reply::failed("") } else { Reply::done("") })
    }
}

pub struct Room {
    pub s: Session,
    pub ws: Arc<Workspace>,
}

pub fn room_over(s: Session, ws: Arc<Workspace>) -> Room {
    let mut s = s;
    s.engine.register(Box::new(Notes(ws.clone()))).unwrap();
    let began = s.host.now_ms();
    s.engine.set_workspace(ws.clone(), began);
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

    pub fn act(&mut self, step: StepId, action: &str, mut args: Value) -> Value {
        args["type"] = json!(action);
        let all: Vec<String> = registry().all().iter().map(|a| a.id.clone()).collect();
        let now = jiff::Timestamp::from_millisecond(self.s.host.now_ms()).unwrap().in_tz("Europe/Berlin").unwrap();
        let checked = registry().check(&args, &all, &now).unwrap_or_else(|e| panic!("not valid: {args}: {e:?}"));
        self.s.engine.within(step, |engine| engine.execute_checked(&checked, "de", true)).tool_result()
    }

    pub fn note(&mut self, step: StepId, text: &str) -> Value {
        self.act(step, "note.add", json!({"text": text}))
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
