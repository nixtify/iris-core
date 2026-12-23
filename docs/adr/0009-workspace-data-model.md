# 0009: Workspace data: who owns storage, notes, task lists, undo, conversation history

Status: accepted (2026-12-21). Builds on 0008 (decisions 4, 5, 11, 13 and 16). It replaces the storage
half of 0006 ("on Android the host owns storage"); the narrow JSON boundary of 0006 stays. Package 2.0 of the plan in
iris-android `docs/ROADMAP.md`. No code: this record fixes tables, fields and rules for packages 2.1, 2.2, 2.4, 2.6,
2.7, J6a and J6b. Its previews follow the open confirmation of package 0.5a (J7). Undo in decision 5 was changed on the
same day by package 2.1f; the addendum there says how.

## Context

Two accepted records contradict each other:

- 0006: on Android the core's `Store` is the app's own table, reached through `Phone::entries`, `entry`, `put_entry`
  and `delete_entry` (`crates/iris-ffi/src/lib.rs`). The table is `entries` in `iris-local.db`, version 3
  (`app.iris.local.LocalStore`), with `kind` REMINDER, TIMER, NOTE or LIST_ITEM. `ReminderScheduler` reads and writes it
  from a `BroadcastReceiver` (boot, time change, the Done, Snooze, Pause, Resume and +1 min buttons). The reason given:
  two SQLite libraries writing the same file from one process can corrupt it.
- 0008 decision 4: the workspace (notes, lists, reminders) lives in the core's SQLite store (`iris-store`) with FTS5.
  The core's CLAUDE.md says the same: notes, lists, reminders and memory are core data; a host shows and edits them but
  does not own a second copy. `iris-store` today only mirrors the `entries` table and is not linked into `iris-ffi`.

What exists now: notes are one flat list, at most 200 characters in the tool schema (`modules/note/module.toml`); list
items are LIST_ITEM rows grouped by `collection_name`, with a tick and nothing else. Conversation context is what the
host passes as `Request::history` per turn; on Android that is `SharedTurns` (process memory, 6 turns, 20 minutes). The
opt-in `ConversationLog` is a debug log, not a history.

On 2026-12-21 the user decided (`plan/entscheidungen-2026-12-21.md`, sections 1, 2, 4, 8 and 11): notes in a folder tree
of any depth that the AI can reorganise, with rendered Markdown; lists become task lists after the model of Tasks.org,
with sections such as one per shop; a task can carry a reminder; reminder, timer and task are three separate things;
larger rebuilds are previewed as a diff and confirmed; conversations are kept for good, grouped by topic, and a topic
can be continued with its context.

## Decisions

### 1. The core owns its data, in files of its own

1. The core keeps its data in two SQLite files that only it opens, through `rusqlite` with its bundled SQLite (3.46.0
   in `libsqlite3-sys` 0.30.1, the version in `Cargo.lock`; the bundled build always enables FTS5):
   - `workspace.db`: folders, notes, task lists, sections, tasks, tags, places, reminders, the undo journal;
   - `history.db`: topics, conversations, messages (decision 8).
   Two files, because history grows without a bound and is deleted, kept or exported on its own terms; nothing needs a
   transaction across both. The host passes the directory when it opens the core; on Android `filesDir/core/`. Cloud
   backup keeps excluding it (today's `data_extraction_rules.xml` sends only shared preferences); device transfer
   includes the `file` domain and therefore the files.
2. Why this is safe: SQLite's "How To Corrupt An SQLite Database File" explains the danger of two SQLite copies in one
   process. Section 2.2: `close()` cancels the POSIX advisory locks "on the same file" for all threads and file
   descriptors of the process; POSIX `fcntl` says the same (locks are removed "when a file descriptor for that file is
   closed"). Section 2.3: each copy of SQLite keeps its own list of open files, so neither can work around that. The
   mechanism is per file, so a file opened by exactly one library is not affected. 0006's rule (one writer library per
   file) stays, applied per file instead of per platform. The host never opens a core file, and the core never opens
   `iris-local.db` on Android, not even for the migration (decision 6).
   The remaining risk is discipline: nothing stops later Kotlin code from opening a core file. Package 2.1 therefore
   adds a test in iris-android that fails when code outside the `Workspace` bridge refers to the core's directory or
   file names, and it checks once on a phone that `Workspace` reports SQLite 3.46.0 (`sqlite_version()`), that is the
   core's own copy and not the platform's.
3. The host reaches the data through one more FFI object, `Workspace`, separate from the engine so that a
   `BroadcastReceiver` can open it without starting the agent. Its calls are JSON in and out like the rest of the
   boundary: `query`, `apply` (an edit made in the UI, journaled as a user step), `undo`, `export`, `import`,
   `import_legacy`, `due_reminders(from, to)`. A callback `changed(tables)` tells the host which tables changed, so
   screens refresh. This replaces `LocalStore.changes`. The exact shapes come with the first FFI package (2.1); a
   change to `iris-ffi` ships with its Android PR.
4. **Reminders move into the core** (package 2.6). The host keeps the alarm plan: `AlarmManager` registrations,
   notifications and the ring screen. On boot or a time change the receiver opens `Workspace`, reads
   `due_reminders` and plans them. Done and Snooze call `apply`. Until 2.6 the reminders stay in `entries`.
5. **Timers stay host state** in `entries` (kind TIMER). `Phone::entries` and its siblings shrink to timers. A timer
   lives for minutes, nothing links to it, it needs no search, undo or export, and its buttons (pause, +1 min, restart)
   act without loading the core. D3 (timer sequences) may revisit this.
6. Desktop: the same two files, through `iris-store`.

Alternatives:

- **The host keeps everything (0006).** The core would reach every folder, note and task row through `Phone`
  callbacks. Search, the tree, moves with cycle checks, undo and the export would have to be written in Kotlin or cross
  the boundary row by row, against the rule that logic that does not need Android belongs in the core. FTS5 would
  depend on what the platform's SQLite enables. We have not checked that.
- **The core opens `iris-local.db` too.** That is the corruption case of section 2.3. Rejected.
- **Timers move as well.** One store and no `Phone::entries` at all, but every timer button in a notification then
  loads the core. The user chose against it on 2026-12-21 (Q1).

The cost not yet known: how long a receiver needs to load `libiris_ffi.so`, open `workspace.db` and read due reminders.
Package 2.6 measures it on a phone and reports the number.

### 2. Notes: folder tree, Markdown, sorting, search

Common to all tables: ids are random UUID strings, like today's entries, and old ids are kept. Times are epoch
milliseconds. Flags are 0/1. Every row has `created_at` and `modified_at`.

| Table | Field | Type | Required | Purpose |
|---|---|---|---|---|
| `folder` | `id` | TEXT | yes | |
| | `parent_id` | TEXT → folder | no | NULL is the top level. Any depth; a move into its own subtree is refused |
| | `name` | TEXT, 1–80, no `/` | yes | Unique among siblings, compared case-folded, so a path like `Schule/Mathe` names one folder |
| | `position` | INTEGER | yes | Manual order among siblings |
| | `sort`, `sort_desc` | TEXT, 0/1 | yes | How this folder lists its content: `manual`, `name`, `created`, `modified` |
| `note` | `id` | TEXT | yes | |
| | `folder_id` | TEXT → folder | no | NULL is the top level |
| | `title` | TEXT, 1–200 | yes | Not unique (the export resolves clashes) |
| | `body` | TEXT | yes, may be empty | Markdown, no length limit in storage |
| | `pinned` | 0/1 | yes | Pinned notes come first in every sort order |
| | `position` | INTEGER | yes | Manual order inside the folder |
| `tag` | `id`, `name` (1–40, unique case-folded), `color` | | | Shared by notes and tasks, so a tag can find both |
| `note_tag` | `note_id`, `tag_id` | | | |

- **Markdown** is stored as text: CommonMark plus GFM task list items (`- [ ]`, `- [x]`). The editor (D4) renders and
  edits bold, italic, headings, bullet and numbered lists, line breaks and tappable checkboxes. A tap on a checkbox is
  an edit of that one line, journaled like any other. No HTML is stored.
- **Long notes**: storage has no limit, a tool result does (0008 decision 16). `note.read` returns a range of lines and
  says how many lines there are, so a long note is read in parts.
- **Sorting** is set per folder; a new folder takes the app's default. Folders come before notes. Name order is
  case-folded and puts numbers in natural order ("Notiz 2" before "Notiz 10"); it is not a full locale collation,
  which is a known limit. **Manual order** is an integer `position` with gaps of 1024: a new item goes after the last
  one, a moved item gets the midpoint of its new neighbours, and when no gap is left the siblings are renumbered in the
  same step. A move usually writes one row. The alternative, fractional string keys, never renumbers but is harder to
  read in the journal and in tests; the gaps make renumbering rare.
- **Search**: an FTS5 table `note_fts` over `title` and `body`, external content, kept in step by triggers, so undo
  and import update it too. Tokenizer `trigram` with `remove_diacritics 1`. Tasks.org uses the same tokenizer and
  option for its task search (`SearchIndexEntities.kt`). Trigram finds parts of words, which German compounds need
  ("milch" finds "Hafermilch"). Its limit: search terms under 3 characters match nothing (FTS5 documentation). Those
  are matched in Rust against titles only, after the same folding as the index (case and diacritics), not with SQL
  `LIKE`, which folds only ASCII letters and would miss "Ä" for "ä". The trigram index is larger than a word index; by
  how much on our data is not measured.

### 3. Task lists, after the model of Tasks.org

The fields below were compared with Tasks.org's public sources: the content provider reference `CONTENT_PROVIDER.md`
(API `v0`, Tasks.org 15.12) and the Room entities in `data/src/commonMain/kotlin/org/tasks/data/entity/`, at commit
`7595ae0` (links at the end). Tasks.org is GPL-3.0; it serves only as a model for the fields, and no code is taken.
In the last column, "provider" names the content provider's column and "entity" the database column.

**Task** (`task`):

| Field | Type | Required | Purpose | Tasks.org |
|---|---|---|---|---|
| `id` | TEXT | yes | Stable id | provider `_id` (long, local to the install); entity `tasks._id` |
| `list_id` | TEXT → list | yes | The list | provider `list_id`; entity `caldav_tasks.cd_calendar` |
| `section_id` | TEXT → section | no | Section, e.g. a shop. NULL: above all sections | none |
| `parent_id` | TEXT → task | no | Subtask; same list as the parent, no cycles | provider `parent_id` (0 = top level); entity `tasks.parent` |
| `title` | TEXT, 1–500 | yes | | provider `title` |
| `description` | TEXT | no | Markdown | provider `notes` ("Markdown, as the user typed it") |
| `due_date` | TEXT `YYYY-MM-DD` | no | Due day | provider `due_date` (epoch ms, 0 = unset) and `due_all_day`; entity `tasks.dueDate` |
| `due_time` | TEXT `HH:MM` | no, only with `due_date` | Time of day | same column with `due_all_day = 0`; the entity marks a time by seconds ≠ 0 (`dueDate % 60000 > 0`) |
| `due_zone` | TEXT, IANA | with `due_time` | Zone of the time | none: "all-day dates are in the device's local time zone" |
| `priority` | INTEGER 0–3 | yes, 0 | 0 none, 1 low, 2 medium, 3 high | provider `priority` `high`, `medium`, `low`, `none`; entity `tasks.importance` 0 = high … 3 = none |
| tags | `task_tag` → `tag` | no | Keywords | provider `/v0/task_tags` and `/v0/tags`; entities `Tag`, `TagData` |
| `place_id` | TEXT → place | no | Where | provider `place_id`; entity `geofences` (task, place, arrival, departure) |
| `completed_at` | INTEGER | no | NULL = open | provider `completed_at` (0 = open); entity `tasks.completed` |
| `position` | INTEGER | yes | Manual order among siblings (same scheme as notes) | entity `tasks.order` |
| `quantity` | REAL > 0 | no | Shopping: "15" | none |
| `unit` | TEXT, ≤ 20 | no | Shopping: "kg", "Packungen" | none |
| `remark` | TEXT, ≤ 200 | no | Shopping: "im Angebot" | none (closest is `notes`) |
| `created_at`, `modified_at` | INTEGER | yes | | provider `created_at`, `modified_at` |

**List** (`list`): `id`; `name` (1–80, unique case-folded; Tasks.org provider `title`, entity `cdl_name`); `color`
(palette key such as `red` or `teal`, empty for none; Tasks.org stores ARGB, provider `color`, entity `cdl_color`);
`position` (provider `order`); `sort` and `sort_desc` (`manual`, `due`, `priority`, `title`, `created`; Tasks.org
offers `due`, `start`, `created`, `modified`, `priority`, `title` as query sort). A palette key instead of ARGB,
because the app maps it to a light and a dark shade and the model can name a colour.

**Section** (`section`): `id`, `list_id`, `name` (1–80, unique in its list), `position`. Tasks.org has no stored
sections: none of the 22 entity files in `data/.../entity/` holds one (as of `7595ae0`); it groups through tags,
places and saved filters (`Filter.kt`). Sections are our own extension, for shopping by shop.

**Tag** (`tag`, shared with notes): `name`, `color`. Tasks.org: provider `name`, `color`, `icon`, `order`.

**Place** (`place`): `id`, `name`, `address`, `lat` and `lon` (optional). Tasks.org: provider `name`, `address`,
`phone`, `url`, `latitude`, `longitude` (required there), `radius`, `color`, `icon`, `order`. We keep only what a task
needs to say where; coordinates stay optional, because finding them would need an online service and the user's
consent. A place is masked like any other place when pseudonyms are on (Q4).

Behaviour taken over from Tasks.org ("Update a task" in `CONTENT_PROVIDER.md`): completing a task completes its
subtasks; reopening a subtask reopens its parents; moving a task to another list takes its subtasks along, and a
subtask moved on its own becomes top level there. A due date with a time keeps its instant across a change of time
zone (that is why `due_zone` exists); a date without a time stays on its calendar day.

**Addendum (2026-12-22, package 2.4a).** What the points above leave open:

- A subtask has no section of its own (`section_id` stays NULL): it is where its parent is. Otherwise every move of the
  parent would have to be repeated below it, and the two could drift apart.
- An item that moves to another list without a named section goes into the section of the same name there, if there is
  one, and above all sections otherwise. No section is ever added for a move.
- Nothing open lies below something done: a new or moved open subtask opens its parents, like reopening does.
- Deleting a section or a place never deletes items; they lose it. A list with items, and an item with subtasks that
  were not named, are only deleted when the caller says that the content goes too.
- `priority` sorts the most important first and `due` the earliest; items without one stay at the end in both directions.
  Something due on a day without a time comes after the times of that day. A time in another zone counts as the moment
  it is for the person.

Not taken over, with the reason:

| Tasks.org | Why not |
|---|---|
| `start_date`, `start_all_day` (entity `hideUntil`) | Hide-until is not needed (Q5) |
| `recurrence` (RRULE), `repeat_from` | Repetition lives on the reminder (decision 4, Q3) |
| `estimatedSeconds`, `elapsedSeconds`, `timerStart` | Time tracking is not asked for |
| `deleted` (soft delete) | The undo journal (decision 5) brings deleted rows back |
| `status` (needs action, in process, cancelled) | CalDAV states; open or done is enough |
| `collapsed` | View state, kept by the host |
| `read_only`, `remoteId`, `uuid`, `calendarUri`, accounts | Sync and calendars; Iris lists are local |
| attachments, comments (`UserActivity`), list and tag `icon` | Not asked for; can be added with a migration |

There is no list `kind` (shopping or tasks): every field is optional and the screen shows what is set. The shopping
rules (sections per shop, quantities) are in the list module's SKILL.md (A4), not in the schema.

### 4. Reminders and the link to a task

`reminder` in `workspace.db` (package 2.6): `id`; `title`; `target_kind` (`task`, `list`, `note` or empty) and
`target_id`; either an absolute time (`date`, `time`, `zone`) or `offset_min` relative to the target task's due time;
`repeat` (today's rule strings of `Entry::repeat` until D3 changes them); `snoozed_until`; `pending`.

The reminder points at the task, not the task at the reminder, so a task can have several, as in Tasks.org
(`/v0/reminders` with `task_id`; types `date_time`, `relative_start`, `relative_due`, `random`, `snooze`,
`location_arrival`, `location_departure`). We take `date_time` and `relative_due` (the advance warning of D3); snooze is
a field, not a type; random and location reminders are not taken. Deleting a task, list or note deletes its reminders
in the same step, and `changed` tells the host to cancel their alarms.

### 5. Changes by the agent: draft, preview, confirmation, undo

**Nothing the user has to confirm is ever confirmed by silence.** A preview follows the rules of the open confirmation
(package 0.5a, J7): it stays open across new messages, and only the tick or a clear yes in a message of the user
commits it. A new request, a timeout or a tool result never does.

- **Draft.** A larger change is built in a draft: a separate SQLite file with the same schema and a copy of the
  workspace's data. The agent's tools work on it for the rest of the step, so reads, search and the tree show the draft
  exactly as the tools left it. The main file stays unchanged, and the screens keep showing it. A draft starts in three
  ways:
  - with the tool `entry.draft`, which the notes and lists skills (A4) tell the model to call before a rebuild of
    several notes or items ("ordne meine Notizen", "mach daraus eine saubere Notiz");
  - by itself on a call of a tool marked `preview = true` in `module.toml`: every workspace tool with risk `delete`,
    `note.rewrite`, `note.merge`, and `note.edit` when its old passage is longer than 1,024 bytes or more than half of
    the note's body [proposal]. Removing a row, or replacing a large part of a note's text, therefore always passes the
    preview, whatever the model decides. A smaller passage edit goes straight in and can be undone;
  - by itself when the step's direct changes would exceed the threshold (next point).
- **Threshold.** The core counts the existing rows whose content a step of the agent changes directly: title, text,
  folder, list, section, parent, tags, pin, fields of an item. `note.edit` and `note.append` count, as they change an
  existing note. Not counted: new rows, ticks (`list.check`), and changes of `position` alone, because renumbering
  siblings can rewrite 40 rows for one move. Before each call the core works out which rows the call would change. If
  the count would then exceed 3 [proposal, tuned by the eval], the draft starts before that call, not after it:
  1. the draft is built from the main file, which already holds the step's earlier direct changes, and the step's
     journal so far is copied into the draft's journal;
  2. in one transaction on the main file the step's direct changes are taken back with that journal, and the `draft`
     row (below) is written;
  3. `changed` is reported, so the app re-plans any alarm the step had changed;
  4. the call runs in the draft, and the preview shows the whole step.
  If step 2 fails because the user changed one of those rows in the seconds in between, the draft file is deleted,
  the earlier changes stay in the main file as a step that can be undone, and the call returns `draft_failed` without
  running; the model tells the user what was done and what was not. A crash between 1 and 2 leaves a draft file without
  a row, which the next start deletes; the main file keeps the earlier changes. Nothing is lost either way.
  With the threshold, "ordne meine Notizen" (mostly moves and new folders) gets a preview even when the model forgets
  `entry.draft`.
- **Other effects in the step that builds the draft.** Time-critical and undoable actions are never held back: a tool
  outside `workspace.db` with risk `act` (timer, alarm, a calendar entry, a Tasks.org task, volume) runs at once, also
  after the draft started, and the preview lists it as done; `entry.undo` takes the whole step back. A tool outside
  that needs its own confirmation (`send`, `delete`, `pay`) is refused with `draft_confirming`, because only one
  confirmation can be open at a time (0.5a, rule 1); the model asks for it after the preview is decided. This applies
  only to the step that builds the draft. Later requests run normally while the preview is open, and "stell den Wecker
  auf 7" works with a preview from the afternoon still waiting.
- **One per-call confirmation less.** Today a `delete` tool stops the loop for a confirmation of its own
  (`Risk::needs_confirmation`, `Outcome::Confirm`). A tool marked `preview` does not: it runs into the draft, and the
  preview is its confirmation, so four deletions in one rebuild need one yes, not four. `modules/README.md` states this
  with 2.2.
- **Preview.** When the step's model round ends, the draft's journal becomes the preview (J7): added green with plus,
  removed red with minus, never by colour alone, moved items marked. The core opens it as a confirmation of 0.5a with
  its own `id`, and the draft is frozen at that revision.
- **Decision** (0.5a, rules 1 to 6, and its rule per risk class): voice alone always works, the tick is never
  required. A draft counts as `delete` when it removes a row that is not merged; otherwise it counts as `act`. A row
  counts as merged when the note it was is removed by `note.merge` and, in the frozen draft, its title and its body
  still stand word for word in another note; the core checks that, not the model. A draft of class `act` is committed
  by a clear yes ("sieht gut aus", "ja, mach"). A draft of class `delete` needs a yes that names the deletion ("ja,
  löschen") or the tick; after a plain "sieht gut aus" Iris asks again and says how to confirm. The core checks
  `named` against the draft as 0.5a describes; the words are in the language data. `yes` commits exactly the frozen
  revision, never anything the model adds at that moment. `no` deletes the draft; discarding cannot fail. `change`
  closes the confirmation without committing; the model goes on working in the same draft ("lass den Schulordner in
  Ruhe"), and the next preview is a new confirmation with a new `id`.
- **Something else in between.** A message that is not about the preview leaves it open (0.5a rule 5). A request
  that writes in the meantime works on the main file directly. It cannot start a second draft: a call that would need
  one returns `draft_exists` and does not run, and what that request had already changed directly stays (undoable).
  The model tells the user that the open preview has to be decided first. If the request touches what the draft
  changed, the commit finds out.
- **Commit.** In one transaction on the main file:
  1. every row in the draft's journal must still equal its `before` image, except for system fields and `position`
     (below);
  2. the journal is replayed; a moved row is placed after the same neighbour as in the draft, and its siblings are
     renumbered when no gap is left;
  3. the same rules the tools enforce are checked again on the result: every `folder_id`, `list_id`, `section_id`,
     `parent_id` and every reminder's `target_id` points at an existing row; a section belongs to the task's list; a
     subtask is in its parent's list; names are unique where decisions 2 and 3 say so; the folder tree and the subtask
     tree have no cycle. Structural references are foreign keys with `ON DELETE RESTRICT` (the bundled SQLite turns
     foreign keys on by default; a test keeps it so), so a row the user added meanwhile under a folder or list that the
     draft deletes stops the replay instead of vanishing; `target_id` points at three tables and is checked by the
     store layer;
  4. the `draft` row is deleted.
  If any check fails, the transaction is rolled back and nothing is committed. The preview names the rows and why
  ("Ordner Schule enthält eine neue Notiz"), and the user can let Iris redo the step on the current data, which is a new
  draft, or discard it. The draft file is deleted after the commit; a crash before that leaves a file without a row.
- **System fields and order.** System fields are written by the system, not by the user: a reminder's `pending`,
  `snoozed_until` and its next time after ringing (2.6). A difference only in system fields is no conflict. If the
  draft deletes the reminder, the deletion wins and its alarm is cancelled. If the draft changes the reminder's other
  fields, they are combined with the main file's system fields. A difference only in `position` is no conflict either:
  order is placed again by neighbour (point 2 above). Undo uses the same rules.
- **Small changes go straight in:** adding notes or items, ticking, and changes to up to 3 existing rows in a step.
  They are one step each and can be undone.
- Scenario 5 of the roadmap reads accordingly: Iris builds the proposed order in a draft and reports per section; the
  preview is the proposal, and the yes commits it.

**The draft file.**

- It lives in `filesDir/core/drafts/<draft id>.db` (beside the core's files, never shared with the host). At most one
  draft is open at a time (`draft_exists`, above).
- It is built in a read transaction on the main file, which gives a consistent snapshot: the schema is created by the
  same code as the main file's, the data rows are copied (`INSERT … SELECT`), the search index is rebuilt. The step
  and journal tables are not copied, so the cost grows with the data, not with 30 days of edit history.
- **Scope.** If the workspace's data is at most 64 MiB [proposal, not measured], the draft holds all of it. Above
  that, the draft holds one scope: the folder of the first changed note with its whole subtree, or the list of the
  first changed item, plus the names and ids of all folders and lists, so moves to another folder still work. A call
  outside the scope returns `draft_scope`, and Iris works one folder or list after the other, each with its own
  preview. Only if one scope alone exceeds the limit is no draft made (`too_large`); then deletions and rewrites inside
  it are left to the app's own editing, which goes straight in and can be undone, and Iris says so.
- It is written as `<id>.db.tmp`, synced to disk and renamed only when complete. A row in the main file (`draft`:
  `id`, `step_id`, `state` building or previewing, `revision`, `schema_version`, `scope`, `created_at`) records it.
- Clean-up runs once per process, under the same lock that creates drafts, so a second `Workspace` opened by a
  receiver cannot delete a draft being built. It deletes every `.tmp` file, every draft file without a row and every
  row without a file. A row in state `building` is discarded with its file, because a half-built draft must never be
  confirmed. If a row in state `previewing` has lost its file, the user is told that the preview was lost.
- A draft in state `previewing` survives a restart of the app, like the open confirmation that shows it (J6); the core
  reopens the confirmation from the row.
- An app update that migrates the main file's schema discards an open draft of the older `schema_version` and tells
  the user. Migrating drafts as well would double the migration code for a rare case; the step can be built again.
- No space left: the copy fails, the `.tmp` file is deleted, the tool returns `no_space` and nothing has changed.
- After `no` the row and the file are deleted.

**Undo: a journal of row changes per step.**

- Two tables: `step` (`id`, `origin` agent, user, import or system, `turn_id`, `label`, `at`, `state` kept or undone)
  and `journal` (`step_id`, `seq`, `table`, `row_id`, `before` JSON or NULL, `after` JSON or NULL). The addendum below
  adds columns to both.
- The store layer writes the journal in the same transaction as the change. Tools never write it, so no tool can
  forget it.
- A step is one request of the user to the agent, from the first tool call to `done`, or one committed draft. In the
  UI a step is one edit: a tick, a move, or one editing session of a note.
- **One undo for everything.** `entry.undo` (module `entry`, executed by the engine) already takes back the last
  turn's changes to the host's entries and device changes with restore tokens (`Engine::take_back`). It becomes the
  only undo: a step also holds the before images of host entries (timers) and the restore tokens, so a request that
  set a timer, wrote a reminder and added items is taken back as a whole. Device restore tokens keep the engine's
  time limit (`undo_ttl_ms`); workspace rows stay undoable for 30 days or the last 100 steps, whichever holds more
  (Q6). The UI's undo buttons call the same path. There is no second undo tool.
- Undo applies the `before` images in reverse order, but only if every row still equals its `after` image (system
  fields and `position` aside) and the result passes the same checks as a commit (references, uniqueness, no cycles).
  Otherwise the undo is refused as a whole and names the rows. Half an undo of data would leave a state nobody made.
  (Since the addendum below, this holds for the columns the step changed, not for whole rows.)
  Device changes are not data: if a step's restore token has expired (`undo_ttl_ms`), the data part is still undone,
  and the answer names the device change that could not be taken back ("die Lautstärke konnte ich nicht
  zurückstellen").
- **Which step `entry.undo` takes.** Asked by the model, it takes the latest step of origin `agent` in the current
  conversation, not a tick the user made in the app in between, not an import and not a system step. The app's undo
  buttons name their step by id.

Alternatives: applying first and letting the user keep or discard afterwards (the first version of this record) lets a
change pass by silence and lets a discard fail once a row has changed. Rejected. Holding one transaction open across
the model's round trips would block the UI's writes for minutes, and on one shared connection they would even land in
the agent's transaction. An overlay of draft rows in the main file avoids the copy, but every query and the search
would have to merge it. `VACUUM INTO` copies the file in one command and gives a consistent snapshot (SQLite,
`lang_vacuum`), but it also copies the journal, and an interrupted run can leave a damaged file; the copy of the data
tables under a temporary name avoids both. SQLite's session extension (invertible changesets, `rusqlite` feature `session`) would give
undo with less code, but its changesets are binary, so the preview would have to decode them anyway.

**Addendum (2026-12-21, package 2.1f): undo by column.** With whole rows, a title set by Iris and a text typed by the
person in the same note blocked each other: neither step could be taken back any more. Every change of a long note also
cost its text twice, even a move. Where the points above say otherwise, this holds:

- **Journal.** A change keeps only the columns that changed in `before` and `after`; a row that came or went is kept as a
  whole. `modified_at` goes along with a change but never counts as one. A change of place in the manual order also keeps
  where the row stood: `old_prev`, the sibling before it, and `old_group`, the siblings it was among.
- **Undo** puts back the columns the step changed and leaves the others alone.
  - It is refused when one of these columns no longer has the value the step left, now or between two writes of the step.
    A row the step added is only removed when all of it still is as the step left it; otherwise text of the person would
    go with it.
  - New numbers from renumbering count neither as a change nor as something to take back. A row that is among other
    siblings by now keeps its place there; one that only the undo puts among other siblings goes behind them.
  - The checks on the result stay. Old and new values that break a rule of the schema together (a time without a date)
    refuse the undo as a whole and name the row.
  - A deleted tag does not keep a note or an item from coming back. Only the link to it stays away, the result names it,
    and the tag never comes back on its own. Every other missing reference refuses the undo as a whole.
    The other way round, what the step tagged goes although the tag is gone, because the link went with it. This holds only
    while the tag does not exist: a link the person took off refuses the undo like every other change.
  - A tag that someone has deleted does not hold up the rest of a step that changed the tag itself. The result names the
    tag, because its old name or color is not back. When there is nothing else to take back, the undo is refused, so the
    step can still go back once the tag is there again. A tag that is only missing because the step that added it is
    undone was not deleted and refuses the undo.
  - `modified_at` becomes the time of the newest change of the row whose step is not undone, looked up in the journal.
    The order in which steps are taken back and brought back therefore makes no difference.
- **Undo is a step** with `undoes`, the id of the step it took back, and with that step's origin and label. Taking it back
  is the redo ("Wiederherstellen"), under the same rules. A step, its undo, the redo and so on change their state
  together, so either the step or its latest redo can be taken back next, with the same result.
- **Effects outside** (host entries, restore tokens) are handed out once, by the first undo, and stay recorded there. A
  redo does not repeat them, and the answer says so.
- **An import** of the host's old rows (`origin = import`, decision 6) cannot be taken back: the host has deleted its own
  rows by then. The Markdown import of decision 7 is a confirmed draft and gets another origin.
- `entry.undo` takes the latest step of the agent that still stands: not an undo, not a step that is undone already, not
  one that has changed nothing, and never the step of the request that asks.
- **Drafts** (package 2.2) journal in the same form. The first check of a commit therefore compares the columns the draft
  changed, and the whole row where the draft deletes one.

What this accepts: two columns that belong together in meaning, such as a title and the text below it, can end up from
different moments. Both are still there, and the alternative was to refuse. A long note that is appended to often still
costs its old and new text each time; package 2.1e measures that on a phone.

### 6. Migration

- Each file carries `PRAGMA user_version`; every later version ships its migration and a test that opens a file of the
  previous version (core CLAUDE.md).
- **Android, the old rows:** the host reads its NOTE and LIST_ITEM rows from `iris-local.db` and passes them as JSON to
  `import_legacy`. The core inserts them under their old ids and ignores ids it already has, so a second run after a
  crash adds nothing. Only after success does the host delete those rows, in its own transaction. Reminders follow the
  same way in 2.6.
- **Notes** go to a folder "Eingang" (the name comes from the language data, in the language set at migration time):
  title = the first line with something in it, cut at a word boundary after at most 60 characters (inside the word
  when the boundary would cost more than half, as with a long web address); body = the whole old text;
  `created_at` is kept (0 becomes the migration time).
- **List items** go to one list per `collection_name` (names that differ only in case are merged), without sections,
  in the order of their old rows. Two names that would become one (cut to 80 characters, or an empty one beside a list
  called like the default) stay two lists, the later with a number; a later run finds the list of each name through the
  items that are there already. Done items get the migration time as `completed_at`, because the old rows do not
  record when they were ticked. "15 Brötchen" stays a title: the migration does not split quantities out of text (0007:
  executors do not re-parse sentences).
- **Desktop:** the core migrates the `entries` table of the file `iris-store` used so far itself; there is only one
  library.
- Tests: JSON of version 3 rows → workspace, imported twice, no duplicates; a desktop file with the version 3 table
  (the fixture of `reads_what_the_android_app_wrote`) → migrated; on Android, old rows are deleted only after a
  successful import.
- The old note and list tools are removed, not kept beside the new ones (0008, consequences).
- **Offline:** the Brain's labels (`note_add`, `note_read`, `list_add`, `list_check`, `list_read`, `list_remove`) keep
  working. Their executors (`skill:notes`, `skill:lists`) are rewritten on the workspace store instead of `Store`:
  `note_add` creates a note in "Eingang", `list_add` adds items to the named list. Adding, ticking and removing one
  named item go straight in and can be undone; emptying a list or removing several items keeps the Brain's own
  question first (`clear.confirm` in `skill:lists`, dialogue state of 0005). Offline there is no model to judge a
  named yes and no preview panel, so the Brain's yes or no is the confirmation there. The replies stay the Brain's
  template sentences.

### 7. Markdown export and import

The core builds the tree as a list of paths and file contents; the host writes and reads them through the Android file
picker (0008 decision 4: export is a host feature; the naming logic needs no Android, so it is in the core).

- The export has two directories, `Notizen/` and `Listen/` (names from the language data), and a hidden `.iris.toml`
  at its root that marks it as an Iris export and records the two directory names, so an import after a change of
  language still finds them.
- A folder is a directory, a note is `<title>.md` with YAML front matter (the title as written among it) and then its text,
  unchanged. Each directory of a folder has a hidden `.iris.toml` with what the folder has besides its content.
- A file name is made from the title, but the title in the front matter is what counts. Names are safe on FAT, exFAT and
  Windows, never lead out of the export, and never clash, also where case does not count; the oldest keeps the plain name.
- The fields and the exact rules for names are next to the code, in `crates/iris-store/src/export/README.md` (moved there
  with package 2.7a).
- Import: the title comes from the front matter, the file name is used only when there is none. A file whose front
  matter has a known `id` updates that note, any other file becomes a new note. Two files with the same `id`: the
  first updates the note, the second becomes a new note, and the import says so. Files without front matter are
  accepted.
  In an Iris export only `Notizen/` is read; any other folder is read whole. One import is one draft (decision 5), so
  the user sees it before it lands.
- Task lists are exported too, as one `.md` file per list in `Listen/`, front matter `kind: list`: sections as
  headings, items as `- [ ]` or `- [x]` with everything that is set in the line. Export only (Q8): a file with
  `kind: list` is skipped by the import wherever it lies, and the import says how many it skipped.
- Package 2.7 tests that export followed by import gives the same tree.

### 8. Conversations, kept and grouped by topic

`history.db`:

| Table | Fields | Purpose |
|---|---|---|
| `topic` | `id`, `title`, `summary` (bounded), `pinned`, `archived`, `last_active_at` | A subject the user comes back to: "Einkauf", "Matheklausur" |
| `conversation` | `id`, `topic_id` (may be NULL), `started_at`, `ended_at`, `summary` | One sitting. A new one starts after a pause (A5: about 30 minutes) or on request |
| `message` | `id`, `conversation_id`, `seq`, `at`, `role` (user, assistant, tool), `text`, `tool_calls` JSON, `result` JSON, `shown` 0/1 | `result` holds the data a card was built from, so the chat can show the card again (0008 decision 3) |
| `message_fts` | trigram over `text` | `history.search` |

- **Opening the app** shows an empty chat with the briefing. Pulling down loads earlier messages page by page
  (`history.page(before, count)`); the gesture and its animation are UI packages, the data allows it.
- **Topics** are assigned by the run after a conversation (0008 decision 13): it gives the conversation an existing or
  a new topic and brings the topic's title and summary up to date. During a conversation the model can look up topics
  (`history.topics`) and open one (`history.open`) without being asked; the chat then shows which topic it
  continues (Q7).
- **Continuing a topic** puts into the prompt, within the conversation budget of package 1.8: the topic summary, the
  summary of its last conversation and its last turns word for word. Which and how many is measured in the eval, not
  fixed here.
- **Clear text only:** messages are stored as the user saw them. Pseudonyms (I1) are applied when text is sent, never
  stored.
- Everything stays on the device. Topic, conversation or everything can be deleted; deleting after a set time is a
  setting (E5), off by default.
- This replaces `SharedTurns` and the `history` the host builds for each turn: the core reads it from `history.db`.
  Whether the opt-in debug log `ConversationLog` stays is decided in J6a.
- Memory files (profile, topic files, diary; 0008 decision 5) are not part of this record.

**Addendum (2026-12-23, package J6a1).** What the points above leave open:

- More fields. `message`: `place` (the order of everything ever said, never given twice; a page ends at one), `source`
  (model, phone, person), `action` (which action an answer of the phone or a result comes from), `informed` (1.18),
  `state` (complete, aborted, failed) and `omitted` (why a result or a text is not there). `conversation`: `receiver` (the provider;
  one per conversation), `processed` (whether the run after it is open, done or given up) and `revision`. `topic`:
  `named_by_user`; a title the person gave is never overwritten. `ended_at` is the time of the last message. At most one
  conversation goes on at a time.
- Not kept: results of the module `notification`, because they are messages of other people, and results over 64 KiB.
  What the model said about them stays. When the phone reads notifications out itself (`notification.read`), its answer is
  their wording, so it is kept without its text. The answer to `notification.reply` holds the person's own words and stays.
- A message is never changed, and there is no undo. Deleting one also deletes what the model made from it: the summary of
  its conversation, and the summary and the title of its topic, unless the person gave the title. The runs that made them
  are due again. No run that was under way at that moment can save its result, whichever conversation it is for
  (`revision`): to file one, it may have read any topic.
- Deleted text leaves the bytes of the file too. `secure_delete` alone does not do that: SQLite leaves old copies of rows
  in the free part of a page when it spreads rows over other pages. So a deletion rewrites the file (`VACUUM`) and empties
  the write-ahead log. If that is cut short, a row in `traces` makes the next start finish it.

### 9. Tools for notes (D1) and task lists (D2)

Names and risk only; schemas come with the packages. Every action id is `<module>.<verb>` (`modules.rs`, `parse`), so
folders belong to `note`, sections and items to `list`, and the undo and the draft to the base module `entry`.

| Tool | Risk | | Tool | Risk |
|---|---|---|---|---|
| `note.tree` (folders and titles, depth limit) | read | | `list.lists` | read |
| `note.read` (line range) | read | | `list.show` (one list with sections and items) | read |
| `note.search` | read | | `list.search` | read |
| `note.create`, `note.append` | act | | `list.create`, `list.update` (name, colour, sort) | act |
| `note.edit` (replace a passage that occurs exactly once) | act; preview above 1,024 bytes | | `list.delete` | delete, preview |
| `note.rewrite` (replace a line range, or the whole body if it fits) | act, preview | | `list.add_section`, `list.rename_section`, `list.move_section` | act |
| `note.move`, `note.rename`, `note.reorder`, `note.pin`, `note.tag` | act | | `list.delete_section` | delete, preview |
| `note.merge` (into one note; no text is lost) | act, preview | | `list.add` (many items in one call, kind `objects`) | act |
| `note.delete` | delete, preview | | `list.update_item`, `list.move_item` (section, list, parent, position) | act |
| `note.create_folder`, `note.rename_folder`, `note.move_folder`, `note.sort_folder` | act | | `list.check` (done or open again) | act |
| `note.delete_folder` (with content) | delete, preview | | `list.delete_items` | delete, preview |
| `entry.draft` (start a draft, decision 5) | read | | `entry.undo` (the last step, decision 5) | act |

`preview` marks the tools that always work in a draft (`note.edit` by the size of its passage). In the step that
builds a draft, tools outside the workspace with risk `act` run, those that need their own confirmation return
`draft_confirming`; later requests are not held back (decision 5). Codes: `draft_confirming`, `draft_exists`,
`draft_failed`, `draft_scope`, `too_large`, `no_space`.

- **Argument kinds for content.** Today's `text` refuses `. : ; ! ? [ ]` (`actions.rs`, `clean`), so a title like "Was?
  Wann" or any Markdown cannot pass, and `message` joins all lines into one. Package 2.1 adds two kinds, each with its
  own tests:
  - `line`: one line, any printable character, no control characters, length in characters (`max`). For titles and
    names.
  - `markdown`: several lines; `\r\n` becomes `\n`; tabs and newlines allowed, other control characters refused;
    nothing else is changed. Its limit `max_bytes` counts the bytes of the JSON-encoded string, because escaping can
    double a character.
  The content is stored and shown, never parsed as a command, so punctuation is no risk here. It reaches the model
  again only as a tool result, which is data.
- **Size.** One call stays within `MAX_ARGUMENTS_BYTES` (8 KiB, `tool.rs`), and the loader refuses a schema whose
  largest call exceeds it (core PR 18). `markdown` arguments get `max_bytes = 6144` [proposal], which leaves room for
  the other arguments. Longer notes are written in parts: `note.create` with the first part and `note.append` for the
  rest; `note.rewrite` replaces one line range at a time, so "mach daraus eine saubere Notiz" on a long note is several
  calls inside one draft and one preview. A single line longer than 6,144 bytes (8,192 minus 6,144 leaves 2,048 bytes
  for the other arguments) cannot be replaced in one call; it is changed passage by passage with `note.edit`, whose
  old and new passage get 3,072 bytes each. This is an accepted limit; a Markdown paragraph that long is rare.
- In tool names the tasks of an Iris list are **items** of the module `list`. `task.*` today means Tasks.org
  (`modules/task`); one word for two stores would make the model pick at random. Package F5 renames that module to
  `tasksorg`. A new task goes to an Iris list unless the user names Tasks.org or has made it the default in the
  settings (Q2).
- `note.merge` is `act`, not `delete`: the merged text is kept, and the preview shows what goes where. Its sources
  count as merged, not removed, only while their text stands word for word in another note of the draft (decision 5);
  otherwise the draft counts as `delete`.
- The write layer refuses text that contains an unresolved pseudonym placeholder (the pattern comes with package 2.8),
  so a placeholder can never become a note's or a task's content.
- Prompt cost: not measured yet. The modules load on demand (`load_module`); packages 2.1 and 2.4 report the tokens of
  their schemas, as the core CLAUDE.md requires.

## Consequences

- `iris-store` gets the schema, migrations, FTS5 tables, triggers and the journal; its crate description ("Android
  uses the app's own database") changes with 2.1.
- `iris-ffi` gets the `Workspace` object. Each change ships with a matching iris-android PR.
- On Android, `LocalStore` shrinks to timers; the library screens read through `Workspace`.
- `module.toml` gets the flag `preview` and the argument kinds `line` and `markdown`.
- Packages: 2.1 notes (decisions 2, 5, 6, 9), 2.2 drafts and preview for the AI's rebuilds (5), 2.4 task lists (3, 5,
  6, 9), 2.6 reminders (1.4, 4), 2.7 export (7), J6a history in the core and J6b in the app (8). Their prerequisites
  from the review of this record are in the project's specs (`plan/specs/2.4-…`, `plan/specs/2.6-…`).
- The draft's preview is a confirmation of package 0.5a, with its rule per risk class; 2.2 builds on it. What 2.2 has
  to measure and test is in `plan/specs/2.2-voraussetzungen-aus-0009.md`.
- 0006 points here for its storage half.

## Questions answered by the user

All answered on 2026-12-21: Q1 on its own, Q2 to Q8 by taking the recommendations.

- **Q1 Where data lives:** decision 1 as written (core files; timers stay in the app).
- **Q2 Where "write that down as a task" goes:** Iris lists by default; Tasks.org when the user names it or picks it as
  the default in the settings. Scenario 2 of the roadmap changes accordingly.
- **Q3 Repeating tasks:** not in the first version; a repeating reminder pointing at the task covers it. A
  `recurrence` field (RRULE, as in Tasks.org) can follow with a migration.
- **Q4 Place of a task:** saved places (name, address), masked like any other place when pseudonyms are on.
- **Q5 Start date / hide until:** not taken over.
- **Q6 How far undo reaches back:** 30 days or the last 100 steps, whichever holds more.
- **Q7 Continuing a topic:** the model may open a topic itself; the chat then shows "weiter bei: <topic>" with a way
  out.
- **Q8 Export of task lists:** also as Markdown (sections as headings, items as `- [ ]`), export only, no import.

## Sources

- Tasks.org content provider reference, API v0:
  <https://github.com/tasks/tasks/blob/7595ae0beaf6b5015f2e6406557f416775559b7f/CONTENT_PROVIDER.md>
- Tasks.org entities (`Task.kt`, `Alarm.kt`, `Tag.kt`, `TagData.kt`, `Place.kt`, `Geofence.kt`, `CaldavCalendar.kt`,
  `CaldavTask.kt`, `SearchIndexEntities.kt`):
  <https://github.com/tasks/tasks/tree/7595ae0beaf6b5015f2e6406557f416775559b7f/data/src/commonMain/kotlin/org/tasks/data/entity>
- Tasks.org license (GPL-3.0): <https://github.com/tasks/tasks/blob/7595ae0beaf6b5015f2e6406557f416775559b7f/LICENSE>
- SQLite, How To Corrupt An SQLite Database File, sections 2.2 and 2.3: <https://www.sqlite.org/howtocorrupt.html>
- SQLite FTS5, trigram tokenizer: <https://www.sqlite.org/fts5.html>
- rusqlite bundled build flags (`SQLITE_ENABLE_FTS5`):
  <https://github.com/rusqlite/rusqlite/blob/master/libsqlite3-sys/build.rs>
