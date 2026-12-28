//! The workspace across the boundary: the core's own notes and lists, for the screens that show and edit them. The tools of the
//! model write into the same store ([`IrisCore::set_workspace`](crate::IrisCore::set_workspace)). Requests and answers are
//! JSON as documented on [`Workspace`] and in `docs/AI_INTEGRATION.md`.

mod answer;
mod apply;
mod legacy;
mod query;

use answer::answered;
use iris_store::workspace::{Error, Table};
use std::path::Path;
use std::sync::Arc;

/// Hears of changes of the workspace.
#[uniffi::export(callback_interface)]
pub trait WorkspaceListener: Send + Sync {
    /// Rows of these tables (`folder`, `note`, `note_tag`, `tag`, `list`, `section`, `task`, `task_tag`, `place`) have
    /// changed, by the person, the model, an undo or an import. Called once per change, on the thread that made it, after
    /// it is kept. `draft` alone names no table: a rebuild was begun, waits for the person now, is worked on again or is
    /// over (`{"get":"about"}` says which).
    ///
    /// Reading the workspace here is fine. Calling `IrisCore` is not: a change of the model comes while `IrisCore` is at
    /// work, and the call would wait for itself. Hand the news on and return.
    fn changed(&self, tables: Vec<String>);
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum WorkspaceError {
    /// `busy`: another connection kept the file for too long; trying again may work. `newer`: the file was written by a
    /// newer version of the app and stays untouched. `failed`: it cannot be opened.
    #[error("{code}")]
    Failed { code: String },
}

impl From<Error> for WorkspaceError {
    fn from(error: Error) -> Self {
        let code = match error {
            Error::UnknownVersion { .. } => "newer",
            Error::Busy => "busy",
            _ => "failed",
        };
        Self::Failed { code: code.into() }
    }
}

/// The notes and the lists, in a file that only the core opens.
///
/// Every answer is a JSON object with `ok`. `{"ok": false, "error": "<code>"}` means that nothing was changed; the codes are
/// `protocol` (the request is not as documented; `at` may say where), `busy` (another connection kept the file for too
/// long), `failed` (the store), and those of the functions. A request that does not fit names the `field` it is about:
/// `not_found`, `name_taken` (with `name`), `cycle`, `not_empty` (with `content`, rows by table), `invalid` (with `fault`: `empty`,
/// `too_long`, `control_character` or `reverses_text`, when it is a name).
#[derive(uniffi::Object)]
pub struct Workspace {
    pub(crate) store: Arc<iris_store::Workspace>,
}

/// Not part of the app's interface: for callers in Rust, the evals and tests.
impl Workspace {
    pub fn over(store: iris_store::Workspace) -> Arc<Self> {
        Arc::new(Self { store: Arc::new(store) })
    }

    pub fn store(&self) -> &iris_store::Workspace {
        &self.store
    }
}

#[uniffi::export]
impl Workspace {
    /// Opens the workspace in the directory `dir` and creates what is missing. Several can be open at once, for example
    /// one in a broadcast receiver; each tells its own listener, and only of its own changes.
    #[uniffi::constructor]
    pub fn open(dir: String, listener: Box<dyn WorkspaceListener>) -> Result<Arc<Self>, WorkspaceError> {
        let store = iris_store::Workspace::open(Path::new(&dir))?;
        store.on_change(move |tables: &[Table]| {
            let names = tables.iter().map(|table| table.name().to_string()).collect::<Vec<_>>();
            listener.changed(if names.is_empty() { vec!["draft".to_string()] } else { names })
        });
        Ok(Self::over(store))
    }

    /// Reads. `request` is one of:
    /// - `{"get":"folder","id":"..."|null,"sort":"manual"|"name"|"created"|"modified","desc":false}`: what lies directly in
    ///   a folder, `null` for the top level. A folder has its own order; `sort` and `desc` are that of the top level and
    ///   can be missing. Answers `path` (`{"id","name"}` from the top level to the folder), `sort` and `desc` (the order it
    ///   is in), `folders` (`{"id","parent_id","name","sort","desc","notes","created_at","modified_at"}`, `notes` counts
    ///   those at any depth) and `notes` (`{"id","folder_id","title","pinned","tags","created_at","modified_at","preview"}`).
    /// - `{"get":"folders","sort":...,"desc":...}`: every folder, each right before those in it: `folders` (`{"id","name",
    ///   "depth"}`, 0 at the top level).
    /// - `{"get":"notes"}`: every note, whatever folder it is in, the one changed last first: `notes`, with `body` in place
    ///   of `preview`.
    /// - `{"get":"note","id":"..."}`: `note` with `body`, and the `path` of its folder.
    /// - `{"get":"search","text":"..."}`: `hits`, the best first (`{"note","path","title","found"}`), `total` and
    ///   `left_out`. `title` and `found` are pieces `{"text","hit"}` to show; `found` is empty when only the title fits.
    ///   `left_out` are words of one or two letters that no note has beside the others: the hits were found without them,
    ///   and the screen says so.
    /// - `{"get":"tags","notes":["..."]}`: `tags`, every one by name (`{"name","color","notes"}`); `notes` is how many of
    ///   these notes carry it.
    /// - `{"get":"lists","here":{"now":<ms>,"zone":"Europe/Berlin"}}`: every list in the order the person gave them, `lists`
    ///   (`{"id","name","color","sort","desc","open","total","overdue","created_at","modified_at"}`). `here` is when and where
    ///   the person is, `overdue` counts what should have been done by then. An empty `color` is none.
    /// - `{"get":"list","id":"...","here":{...}}`: `list`, its `items` above all sections and its `sections` (`{"id","name",
    ///   "items"}`), sorted as the list says. An item (`{"id","list_id","section_id","parent_id","title","description",
    ///   "quantity","unit","remark","due":{"date","time","zone"}|null,"priority":0..3,"place_id","completed_at","tags",
    ///   "overdue","depth","created_at","modified_at"}`) stands before its subtasks, whose `depth` is one more.
    /// - `{"get":"search_items","text":"...","here":{...}}`: `hits` as for the notes, with `item` and `list` (`{"id","name"}`),
    ///   `total`, and `left_out`: the short words these were found without.
    /// - `{"get":"about"}`: `inbox` (the id of the folder for notes without a place, or null), `sqlite` (the version of
    ///   the database library) and `draft`: `"building"` while a rebuild is being worked out, `"waiting"` while it waits
    ///   for the person's decision, else null.
    /// - `{"get":"draft","draft":"<id>"}`: what the draft of a question would change. `revision`, `counts` for each `object`
    ///   (`added`, `removed`, `merged`, `changed`, `moved`, `unchanged`; what is zero is left out), `rows` in the order of the
    ///   tree and `done`, reminders kept in the workspace that the request has set already, which a no leaves (none before
    ///   reminders are kept there; what else the request has done, such as a timer, is in `args.done` of the question). A row is `{"kinds","object","id",
    ///   "title","path"}` with `parent`, `from` (the path before), `into`, `was` and `now` (the columns that differ),
    ///   `tags_given`, `tags_taken`, `text` (how many lines of its text differ) and `loses` (it stays but words of it are
    ///   gone) where they apply. `kinds` is `["added"]`, `["removed"]`, `["merged"]` or `moved`, `changed` or both.
    ///   `draft_gone` once it is decided.
    /// - `{"get":"draft_text","draft":"<id>","object":"note"|"list_item","id":"..."}`: the text before and after, as `places`
    ///   (`{"old_first","new_first","lines":[{"side":"both"|"old"|"new","pieces":[{"text","marked"}]}]}`), or `old` and
    ///   `new` whole when comparing took too long. Not for the main thread.
    pub fn query(&self, request: String) -> String {
        answered(query::run(&self.store, &request))
    }

    /// Changes something for the person, as one step for undo. `request` is `{"changes":[...],"label":"...","step":"...",
    /// "keep_open":false}`; only `changes` is required. All of them are made, or none. They are:
    /// - `{"do":"folder.create","parent_id":"..."|null,"name":"...","sort"?,"desc"?}`,
    ///   `{"do":"folder.update","id","name"?,"sort"?,"desc"?}`, `{"do":"folder.place","id","parent_id":"..."|null,"slot"?}`,
    ///   `{"do":"folder.delete","id","with_content":false}`
    /// - `{"do":"note.create","folder_id":"..."|null,"title"?,"body"?}` (without a title the first line of the text becomes
    ///   it), `{"do":"note.update","id","title"?,"body"?,"pinned"?}`, `{"do":"note.place","id","folder_id":"..."|null,"slot"?}`,
    ///   `{"do":"note.delete","id"}`, `{"do":"note.tag","id","add":["..."],"remove":["..."]}`
    ///
    /// - `{"do":"list.create","name","color"?,"sort"?,"desc"?}`, `{"do":"list.update","id","name"?,"color"?,"sort"?,"desc"?}`,
    ///   `{"do":"list.place","id","slot"}`, `{"do":"list.delete","id","with_content":false}`; `sort` is `"manual"`, `"due"`,
    ///   `"priority"`, `"title"` or `"created"`
    /// - `{"do":"section.create","list_id","name"}`, `{"do":"section.update","id","name"}`, `{"do":"section.place","id","slot"}`,
    ///   `{"do":"section.delete","id"}` (its items stay on the list)
    /// - `{"do":"item.create","title","list_id"|"section_id"|"parent_id","slot"?,"content"?}`, `{"do":"item.update","id",
    ///   "title"?,"content"?}`, `{"do":"item.place","id","list_id"?|"section_id"?|"parent_id"?,"slot"?}`, `{"do":"item.check","id",
    ///   "done":true}` (takes its subtasks along; open again, what it is below), `{"do":"item.delete","id","with_subtasks":false}`,
    ///   `{"do":"item.tag","id","add":["..."],"remove":["..."]}`. `content` is `{"description"?,"quantity"?,"unit"?,"remark"?,
    ///   "due"?,"priority"?,"place_id"?}`: what is missing stays, `null` or an empty text takes it away
    ///
    /// `slot` is `"first"`, `"last"` or `{"after":"<id>"}`: the place in the manual order. `null` is the top level.
    ///
    /// Answers `ids` (one for each change, that of what it made or null) and `step`: its id for [`Workspace::undo`], or null
    /// when nothing is different. With `keep_open` the step stays open, and the next request goes on with it when it
    /// names it as `step`: everything typed into one note is taken back together. The request without `keep_open` ends the
    /// step; its `changes` may be empty. After an error a step from before stays open. The first problem is told, its
    /// `field` as `changes[1].name`; only `name_taken`, found once all changes are made, has no number. Only a step of the
    /// person can be named (`not_yours`); one that has ended is `step_closed`, an unknown one `gone`.
    pub fn apply(&self, request: String) -> String {
        answered(apply::run(&self.store, &request))
    }

    /// Takes a step back, all of it or nothing. Answers `step` (this undo, which can be taken back itself), `changed` (false
    /// when nothing was left to do), `undone` (`{"id","kind","title","was"}`, `was` is `created`, `deleted` or `changed`),
    /// `lost` (`{"kind","title","tag"}`: what came back without a tag that was deleted since; without `tag` it is the tag that
    /// stays deleted) and `not_undone` (what the step did outside of the workspace, such as a timer; that stays).
    ///
    /// Refused as `changed_since` with `rows` (`{"kind","title","reason"}`) when something was changed after the step,
    /// `gone` (unknown or taken back already), `imported` (an import is never taken back) or `draft_open`.
    pub fn undo(&self, step: String) -> String {
        answered(apply::undo(&self.store, &step))
    }

    /// Brings in the notes and list items from before the workspace, in a step of its own that cannot be taken back.
    /// `request` is `{"lang":"de","entries":[...]}` with the entries as the phone stores them; those of other kinds are
    /// passed over. Notes go into the inbox, items into the lists of their names. One entry that cannot be read refuses all
    /// of them (`protocol`, `at` is `entries[3]`). What is there already is left alone, so it can be run again.
    ///
    /// Answers `notes` and `list_items`, how many are new. The old rows may be deleted after `ok`.
    pub fn import_legacy(&self, request: String) -> String {
        answered(legacy::run(&self.store, &request))
    }
}
