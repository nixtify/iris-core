# 0009: Workspace data: who owns storage, notes, task lists, undo, conversation history

Status: proposed (2026-12-21). Builds on 0008 (decisions 4, 5, 11, 13 and 16). Once accepted it replaces the storage
half of 0006 ("on Android the host owns storage"); the narrow JSON boundary of 0006 stays. Package 2.0 of the plan in
iris-android `docs/ROADMAP.md`. No code: this record fixes tables, fields and rules for packages 2.1, 2.4, 2.6, 2.7 and
the history package.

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
   process. POSIX `close()` drops every advisory lock the process holds on that file (section 2.2), and each copy keeps
   its own list of open files, so neither can work around it (section 2.3). The mechanism is per file. A file opened by
   exactly one library is not affected. That last step is our reading of section 2.2; the page does not state it in
   those words. So 0006's rule (one writer library per file) stays, applied per file instead of per platform. The host
   never opens a core file, and the core never opens `iris-local.db` on Android, not even for the migration
   (decision 6).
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
  loads the core. This is the user's choice (open question Q1).

The cost not yet known: how long a receiver needs to load `libiris_ffi.so`, open `workspace.db` and read due reminders.
Package 2.6 measures it on a phone and reports the number.

### 2. Notes: folder tree, Markdown, sorting, search

Common to all tables: ids are random UUID strings, like today's entries, and old ids are kept. Times are epoch
milliseconds. Flags are 0/1. Every row has `created_at` and `modified_at`.

| Table | Field | Type | Required | Purpose |
|---|---|---|---|---|
| `folder` | `id` | TEXT | yes | |
| | `parent_id` | TEXT → folder | no | NULL is the top level. Any depth; a move into its own subtree is refused |
| | `name` | TEXT, 1–80 | yes | Unique among siblings, compared case-folded, so a path like `Schule/Mathe` names one folder |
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
  ("milch" finds "Hafermilch"). Its limit: search terms under 3 characters match nothing (FTS5 documentation), so those
  fall back to `LIKE`. The trigram index is larger than a word index; by how much on our data is not measured.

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
consent.

Behaviour taken over from Tasks.org ("Update a task" in `CONTENT_PROVIDER.md`): completing a task completes its
subtasks; reopening a subtask reopens its parents; moving a task to another list takes its subtasks along, and a
subtask moved on its own becomes top level there. A due date with a time keeps its instant across a change of time
zone (that is why `due_zone` exists); a date without a time stays on its calendar day.

Not taken over, with the reason:

| Tasks.org | Why not |
|---|---|
| `start_date`, `start_all_day` (entity `hideUntil`) | Hide-until is not asked for; Q5 |
| `recurrence` (RRULE), `repeat_from` | Repetition lives on the reminder (decision 4); Q3 |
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

### 5. Undo: a journal of row changes per step

- Two tables: `step` (`id`, `origin` agent, user or import, `turn_id`, `label`, `at`, `state` open, kept or undone) and
  `journal` (`step_id`, `seq`, `table`, `row_id`, `before` JSON or NULL, `after` JSON or NULL).
- The store layer writes the journal in the same transaction as the change. Tools never write it, so no tool can
  forget it.
- A step is one request of the user to the agent, from the first tool call to `done`, including a confirmation and
  anything said in between (0008 decision 11). In the UI a step is one edit: a tick, a move, or one editing session of
  a note. "Ordne meine Notizen" is therefore one step, however many tools it calls.
- Undo applies the `before` images in reverse order, but only if every row still equals its `after` image. If the user
  changed one of the rows since, the undo is refused as a whole and names the rows. Half an undo would leave a state
  nobody made.
- **Preview and confirmation** (the user's decision 8 of 2026-12-21): the agent's changes are applied and the step stays `open`.
  The chat shows the step's journal as a diff (added green with plus, removed red with minus, moved items marked) with
  a tick to keep and a cross to discard; discarding is undo. Saying "sieht gut aus" keeps it too. Delete tools still
  ask before they run (risk `delete`); for them the core runs the call inside a savepoint, collects the journal it
  would write, rolls back, and the confirmation card shows that diff. An open step is kept when the next request
  starts.
- Kept: 30 days or the last 100 steps, whichever holds more. A proposal; Q6.

Alternatives: SQLite's session extension (exact invertible changesets, `rusqlite` feature `session`) gives undo with
less code, but its changesets are binary, so the diff preview would have to decode them anyway. A copy of the database
per step (`VACUUM INTO`) is simple, but copies everything each time and an undo would also throw away later,
unrelated changes. Holding one transaction open across the model's round trips would block the UI for minutes.

### 6. Migration

- Each file carries `PRAGMA user_version`; every later version ships its migration and a test that opens a file of the
  previous version (core CLAUDE.md).
- **Android, the old rows:** the host reads its NOTE and LIST_ITEM rows from `iris-local.db` and passes them as JSON to
  `import_legacy`. The core inserts them under their old ids and ignores ids it already has, so a second run after a
  crash adds nothing. Only after success does the host delete those rows, in its own transaction. Reminders follow the
  same way in 2.6.
- **Notes** go to a folder "Eingang" (the name comes from the language data, in the language set at migration time):
  title = the first line, cut at a word boundary after at most 60 characters; body = the whole old text;
  `created_at` is kept (0 becomes the migration time).
- **List items** go to one list per `collection_name` (names that differ only in case are merged), without sections,
  in the order of their old rows. Done items get the migration time as `completed_at`, because the old rows do not
  record when they were ticked. "15 Brötchen" stays a title: the migration does not split quantities out of text (0007:
  executors do not re-parse sentences).
- **Desktop:** the core migrates the `entries` table of the file `iris-store` used so far itself; there is only one
  library.
- Tests: JSON of version 3 rows → workspace, imported twice, no duplicates; a desktop file with the version 3 table
  (the fixture of `reads_what_the_android_app_wrote`) → migrated; on Android, old rows are deleted only after a
  successful import.
- The old note and list tools are removed, not kept beside the new ones (0008, consequences).

### 7. Markdown export and import

The core builds the tree as a list of paths and file contents; the host writes and reads them through the Android file
picker (0008 decision 4: export is a host feature; the naming logic needs no Android, so it is in the core).

- A folder is a directory, a note is `<title>.md` with YAML front matter: `id`, `tags`, `pinned`, `position`,
  `created`, `modified`. Each directory has a hidden `.iris.toml` with the folder's `id`, `sort` and `position`.
- File names: `/ \ : * ? " < > |` and control characters become `_`; trailing dots and spaces are trimmed; at most 120
  bytes of UTF-8, cut on a character boundary; an empty title gets "Unbenannt" from the language data.
- Name clashes are found case-insensitively after cleaning, because many targets (FAT and exFAT memory cards, several
  document providers) do not tell `Notiz.md` and `notiz.md` apart. The oldest note keeps the name, the others get
  ` (2)`, ` (3)` in order of creation. Folders the same way. `Schule.md` and `Schule/` do not clash.
- Import: a file whose front matter has a known `id` updates that note, any other file becomes a new note. Files
  without front matter are accepted (title = file name). One import is one undo step.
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
  (`history.topics`) and open one (`history.open`).
- **Continuing a topic** puts into the prompt, within the conversation budget of package 1.8: the topic summary, the
  summary of its last conversation and its last turns word for word. Which and how many is measured in the eval, not
  fixed here.
- **Clear text only:** messages are stored as the user saw them. Pseudonyms (I1) are applied when text is sent, never
  stored.
- Everything stays on the device. Topic, conversation or everything can be deleted; deleting after a set time is a
  setting (E5), off by default.
- This replaces `SharedTurns` and the `history` the host builds for each turn: the core reads it from `history.db`.
  Whether the opt-in debug log `ConversationLog` stays is decided in the history package.
- Memory files (profile, topic files, diary; 0008 decision 5) are not part of this record.

### 9. Tools for notes (D1) and task lists (D2)

Names and risk only; schemas come with the packages. Every write goes through the journal, so `act` is undoable.

| Tool | Risk | | Tool | Risk |
|---|---|---|---|---|
| `note.tree` (folders and titles, depth limit) | read | | `list.lists` | read |
| `note.read` (line range) | read | | `list.show` (one list with sections and items) | read |
| `note.search` | read | | `list.search` | read |
| `note.create` | act | | `list.create`, `list.update` (name, colour, sort) | act |
| `note.edit` (replace a passage that occurs exactly once) | act | | `list.delete` | delete |
| `note.append` | act | | `section.create`, `section.rename`, `section.move` | act |
| `note.rewrite` (whole body, for "make it clean Markdown") | act | | `section.delete` | delete |
| `note.move`, `note.rename`, `note.reorder`, `note.pin`, `note.tag` | act | | `item.add` (many in one call, A3: title, section, quantity, unit, remark, due, priority, tags, parent) | act |
| `note.merge` (into one note; no text is lost) | act | | `item.update`, `item.move` (section, list, parent, position) | act |
| `note.delete` | delete | | `item.check` (done or open again) | act |
| `folder.create`, `folder.rename`, `folder.move`, `folder.sort` | act | | `item.delete` | delete |
| `folder.delete` (with content) | delete | | `workspace.undo` (one step) | act |

- A task of an Iris list is called an **item** in tool names. `task.*` today means Tasks.org (`modules/task`); one word
  for two stores would make the model pick at random. Package F5 renames that module to `tasksorg`.
- `note.merge` is `act`, not `delete`: the merged text is kept and the journal can bring the old notes back.
- The write layer refuses text that contains an unresolved pseudonym placeholder (the pattern comes with package 2.8),
  so a placeholder can never become a note's or a task's content.
- Prompt cost: not measured yet. The modules load on demand (`load_module`); packages 2.1 and 2.4 report the tokens of
  their schemas, as the core CLAUDE.md requires.

## Consequences

- `iris-store` gets the schema, migrations, FTS5 tables, triggers and the journal; its crate description ("Android
  uses the app's own database") changes with 2.1.
- `iris-ffi` gets the `Workspace` object. Each change ships with a matching iris-android PR.
- On Android, `LocalStore` shrinks to timers; the library screens read through `Workspace`.
- Packages: 2.1 notes (decisions 2, 5, 6, 9), 2.4 task lists (3, 5, 6, 9), 2.6 reminders (1.4, 4), 2.7 export (7).
  The history (decision 8) needs a package of its own after 1.8 (core and Android FFI); it is not in the plan yet.
- When this record is accepted, 0006 gets a line pointing here.

## Open questions for the user

Each has a recommendation; an answer of "Empfehlung passt" accepts all of them.

- **Q1 Where data lives.** Recommended: decision 1 as written (core files; timers stay in the app). Alternative: timers
  move too.
- **Q2 Where "write that down as a task" goes:** Iris lists or Tasks.org? Scenario 2 of the roadmap says Tasks.org.
  Recommended: Iris lists by default, Tasks.org when the user names it or picks it as the default in the settings.
- **Q3 Repeating tasks** ("take out the bin every Tuesday"): in the first version? Recommended: not yet; a repeating
  reminder pointing at the task covers it. A `recurrence` field (RRULE, as in Tasks.org) can follow with a migration.
- **Q4 Place of a task:** free text or saved places? And places are pseudonymised (section 4 of the decisions), but
  tasks go in clear text: which wins for a task's place? Recommended: saved places (name, address), masked like any
  place.
- **Q5 Start date / hide until** (Tasks.org `start_date`): needed? Recommended: no.
- **Q6 How long undo reaches back:** recommended 30 days or the last 100 steps.
- **Q7 Continuing a topic:** automatically (the model notices "that's about the maths exam again") or only when the user
  picks the topic? Recommended: the model may open a topic itself and the chat shows "weiter bei: Matheklausur" with a
  way out.
- **Q8 Export of task lists:** also as Markdown (sections as headings, items as `- [ ]`)? Recommended: yes, export
  only, no import.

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
