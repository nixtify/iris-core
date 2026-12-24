//! The Iris engine.
//!
//! One utterance goes in, one [`Reply`] comes out. Nothing here knows Android: time, storage,
//! alarms, task apps and calendars are reached through the [`Host`] and [`Store`] traits, so the
//! whole assistant runs and is tested on a desktop.
//!
//! No word of any spoken language is written in this crate's code. Language lives in
//! `core/lang/<code>.toml` ([`LangPack`]) and in each skill's own language files.

pub mod actions;
mod correction;
pub mod engine;
pub mod entry;
pub mod host;
pub mod labels;
pub mod lang;
pub mod lengths;
pub mod modules;
pub mod reply;
pub mod ring;
pub mod sequence;
pub mod skill;
pub mod steps;
pub mod store;
pub mod target;
pub mod text;
pub mod time;
pub mod tool;
mod undo;

pub use engine::{Classifier, ConversationContext, Engine, NoClassifier, Prediction};
pub use entry::{Entry, EntryKind};
pub use host::{AlarmApp, AlarmRequest, AlarmState, Capability, DeviceAction, DeviceResult, ExternalEvent, ExternalList, ExternalTask, Host, HostError, LevelChange, Notice, NowPlaying, SoundMode};
pub use lang::{LangPack, Messages};
pub use reply::{Card, Reply, ReplyKind};
pub use ring::Ring;
pub use sequence::{Sequence, Step};
pub use skill::{Cx, Skill, SkillError, Slots};
pub use store::{MemoryStore, RecordingStore, Store};
pub use target::Target;
pub use text::Utterance;
pub use undo::StepId;
