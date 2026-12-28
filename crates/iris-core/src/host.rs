//! What the engine asks of the device it runs on. Android implements this; tests use a fake.
//!
//! A skill may only use what its manifest declares, and the engine checks that against
//! [`Host::has`] when the skill is registered.

use crate::entry::Entry;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Wake the app at an entry's due time (alarms, notifications).
    Schedule,
    /// Alert the user when a timer ends: the app may show the notifications of its timers. A phone can plan an alarm
    /// without it, and then nobody hears it.
    RingTimer,
    /// The same for a reminder that is due. The user can switch off one kind of notification and keep the other.
    RingReminder,
    /// Alert at the minute. Without it Android may put an alarm off.
    RingExact,
    /// Moves a timer sequence on by itself (`Entry::sequence`, docs/AI_INTEGRATION.md). An app that does not know the
    /// field would drop it and ring for the first step only, so without this no sequence is offered.
    TimerSequence,
    /// The user's task app (Tasks.org, jtx Board, OpenTasks, CalDAV).
    Tasks,
    /// The device calendar.
    Calendar,
    Http,
    Location,
    /// Setting and asking for alarms through the device's clock app.
    Alarm,
    /// The phone's own settings (volume, brightness, sound mode), what is playing, and the web browser.
    Device,
    /// Reading notifications of other apps and answering them.
    Notifications,
    /// The camera's torch.
    Flashlight,
    /// The contacts, to call someone.
    Contacts,
    /// A maps app that takes a destination.
    Maps,
    /// Controlling the media player and asking what plays.
    Media,
    /// Launching other apps.
    Apps,
    /// Weather data the user has set up.
    Weather,
    /// Reading the device calendar.
    CalendarRead,
    /// At least one part of a day's overview is set up: the weather, the school, the calendar or the task app. Each part
    /// may be missing, so the overview needs none of them by name.
    Day,
    /// The school timetable and homework the user connected.
    School,
    /// Web research with the service the user chose (Lumo); the question leaves the phone.
    Research,
    /// An anime tracker app that shares its lists with Iris (reading; writing only where the user allowed it).
    Tracker,
    /// Online lookups the user allowed (song lyrics from genius.com); the title leaves the phone.
    Lookups,
    /// What the user asked Iris to remember about them, on the phone.
    Memory,
    /// The core's own notes and lists (`iris-store`). Not the phone's to answer: it is there as soon as the host has opened
    /// it ([`crate::Engine::set_workspace`]).
    Workspace,
    /// Asking the user about a draft of the workspace before it counts. As with the workspace it is the host that turns it on
    /// ([`crate::Engine::set_previews`]).
    Preview,
    /// The user's own shortcuts (favorites): apps and links under a name of their choice.
    Favorites,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    /// The device has no such thing, or the user has not connected it.
    Unavailable,
    /// The user has not granted the permission.
    Denied,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalList {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalTask {
    pub title: String,
    pub due_at: Option<i64>,
    /// No time of day: the task is due on that day.
    pub date_only: bool,
    pub list_id: Option<String>,
    pub repeat: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalEvent {
    pub title: String,
    pub start_at: i64,
    pub minutes: u32,
    pub repeat: String,
}

/// An alarm to set: the next time the clock shows `hour:minute`, at `at_ms`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlarmRequest {
    pub at_ms: i64,
    pub hour: u8,
    pub minute: u8,
    /// ISO weekdays (Monday = 1) the alarm repeats on; empty for a single alarm.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<u8>,
}

/// Which app the phone's next alarm belongs to. The phone names the next alarm of all apps, but only the clock app takes
/// requests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlarmApp {
    /// The clock app, the one [`DeviceAction::DismissAlarm`] goes to.
    Clock,
    Other,
    #[default]
    Unknown,
}

/// What the phone tells of its alarms, all of the same moment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlarmState {
    /// The time of the next alarm that will ring, in milliseconds. One that rings now is no longer the next.
    pub next: Option<i64>,
    pub next_app: AlarmApp,
    /// A timer or reminder of Iris is the phone's next alarm, which is then not `next`. The phone names only the first, so
    /// whether the user has set an alarm after it is not known. (Android up to 11, later only with restricted battery use.)
    pub hidden: bool,
    /// Something rings that is not Iris: an alarm, or a timer of the clock app, which sounds the same to the phone. An
    /// alarm that only vibrates is not noticed. False also when the phone cannot tell.
    pub ringing: bool,
}

/// How a level (volume, brightness) should change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LevelChange {
    Up,
    Down,
    /// To `percent`.
    Set,
    /// Brightness only: let the phone decide.
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundMode {
    Ring,
    Vibrate,
    Silent,
}

/// A change to the phone itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum DeviceAction {
    /// `ring`: the ringer, otherwise media.
    Volume { ring: bool, change: LevelChange, percent: Option<u8> },
    Brightness { change: LevelChange, percent: Option<u8> },
    SoundMode { mode: SoundMode },
    DoNotDisturb { on: bool },
    /// Open a web search for `query` in the browser.
    WebSearch { query: String },
    /// Ask the clock app to dismiss an alarm: the one at `hour:minute`, or the next one when no time is given.
    DismissAlarm {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hour: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        minute: Option<u8>,
    },
}

/// What a [`DeviceAction`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceResult {
    /// The level the phone reports afterwards, for volume and brightness.
    #[serde(default)]
    pub percent: Option<u8>,
    /// Hand this back to [`Host::restore`] to undo the change. `None`: it cannot be undone.
    #[serde(default)]
    pub restore: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NowPlaying {
    pub title: String,
    #[serde(default)]
    pub artist: String,
}

/// A notification of another app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// Names this notification for [`Host::reply_to`].
    pub key: String,
    /// The app's name.
    pub app: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    /// It offers a reply field.
    #[serde(default)]
    pub can_reply: bool,
}

pub trait Host: Send + Sync {
    fn now_ms(&self) -> i64;
    /// IANA name of the device's time zone.
    fn zone(&self) -> String;
    fn has(&self, _capability: Capability) -> bool {
        false
    }
    /// The platform: only modules made for it are offered (`profiles` in `modules/<id>/module.toml`).
    fn profile(&self) -> crate::modules::Profile {
        crate::modules::Profile::Mobile
    }
    /// A user setting, by key ("reminder.destination").
    fn setting(&self, _key: &str) -> Option<String> {
        None
    }
    /// Arrange for the user to be alerted when `entry` is due. Replaces an earlier plan for the same id. An error means
    /// that the user will not notice it: `Denied` for want of the permission. Skills plan through [`crate::ring::plan`].
    fn schedule(&self, _entry: &Entry) -> Result<(), HostError> {
        Err(HostError::Unavailable)
    }
    fn unschedule(&self, _id: &str) {}
    fn task_lists(&self) -> Result<Vec<ExternalList>, HostError> {
        Err(HostError::Unavailable)
    }
    /// Returns the name of the list the task went to.
    fn create_task(&self, _task: &ExternalTask) -> Result<String, HostError> {
        Err(HostError::Unavailable)
    }
    /// Returns the name of the calendar the event went to.
    fn create_event(&self, _event: &ExternalEvent) -> Result<String, HostError> {
        Err(HostError::Unavailable)
    }
    /// Asks the clock app to set an alarm. `Ok(true)`: the device confirmed it; `Ok(false)`: it was handed over and nothing more is known.
    fn set_alarm(&self, _alarm: &AlarmRequest) -> Result<bool, HostError> {
        Err(HostError::Unavailable)
    }
    /// The next alarm, whose it is, and whether one rings. Asked in one go: two answers would be of two moments.
    fn alarm_state(&self) -> AlarmState {
        AlarmState::default()
    }
    /// Opens the clock app's list of alarms.
    fn show_alarms(&self) -> Result<(), HostError> {
        Err(HostError::Unavailable)
    }
    /// Keeps a small value for later, also across restarts (read back with [`Host::setting`]). `None` removes it.
    fn keep(&self, _key: &str, _value: Option<&str>) {}
    /// Changes the phone. `Denied`: the permission is missing and the host has opened the screen to grant it;
    /// `Failed`: Android did not apply it.
    fn device(&self, _action: &DeviceAction) -> Result<DeviceResult, HostError> {
        Err(HostError::Unavailable)
    }
    /// Undoes a [`DeviceAction`] with the token its result carried.
    fn restore(&self, _token: &str) -> Result<(), HostError> {
        Err(HostError::Unavailable)
    }
    /// What the active media player plays. `Ok(None)`: a player is there but names no title.
    fn now_playing(&self) -> Result<Option<NowPlaying>, HostError> {
        Err(HostError::Unavailable)
    }
    /// Notifications of other apps, newest first; `from` (may be empty) matches the app's name or the title.
    fn notifications(&self, _from: &str) -> Result<Vec<Notice>, HostError> {
        Err(HostError::Unavailable)
    }
    /// Answers the notification `key` with `message` through its reply field.
    fn reply_to(&self, _key: &str, _message: &str) -> Result<(), HostError> {
        Err(HostError::Unavailable)
    }
}
