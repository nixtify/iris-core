# Drafts

How a larger rebuild of notes and lists is made in a copy and lands as a whole or not at all. Why it is done this way is in
`docs/adr/0009`, decision 5. The code is in `src/workspace/draft/`; the engine that writes rows back, for undo and for
drafts alike, is `src/workspace/replay.rs`.

## The way of a draft

| Call | What happens |
|---|---|
| `begin_draft(step, near)` | Copies the workspace into the draft's file. Then, in one transaction, takes what the step has changed so far out of the workspace, except for the reminders it has set, and writes the row in `draft`. |
| `open_draft(id)` | Gives `read`, `edit`, `try_read` and `try_edit` as on the workspace. Everything built on `Reader` and `Edit` (notes, lists, search) works in it unchanged. |
| `edit_at_once(step, f)` | Sets reminders for the step of the draft: in the workspace now, and in the draft. See "Reminders do not wait". |
| `OpenDraft::deletions()` | The rows a yes would delete, see below. |
| `OpenDraft::diff()`, `compare(table, id)` | What the person sees before the yes, see below. |
| `freeze_draft(id)` | Ends the building. The draft gets a new `revision` and cannot change any more. |
| `resume_draft(id)` | Goes on building after the person asked for something else. The old revision is void. |
| `commit_draft(id, revision)` | The yes: writes the changes of that revision into the workspace, all or nothing. |
| `reject_draft(id)` | The no: nothing of the step's data stays but the reminders it has set. Returns what the step had changed before the draft, so the answer can say that it went too. What the step did outside the workspace stays recorded with it. |
| `abort_draft(id)` | The model failed or the work was stopped: the draft goes, what the step had changed before it comes back. |

There is one draft at a time. It never expires. Its step stays open as long as it does. Meanwhile it cannot be undone,
cannot change anything but reminders in the workspace beside the draft, and is not cleared away with old steps. The commit
makes the step the latest one, so "take that back" means the rebuild, however long it has waited.

Between the copy and the transaction of `begin_draft` the workspace is not locked. If the person changes a row of the step
in that time, there is no draft, the step keeps its changes, and the error names the rows (`draft_failed`). If the step
itself goes on in that time, the answer is `draft_state`.

## The file

`drafts/<id>.db` beside `workspace.db`. It is a workspace of its own: the same tables, created by the same scripts, with a
search index of its own, the data rows, `meta`, and the step under its id with its journal so far. The journal of other
steps is not copied, so the cost grows with the data and not with the history. It has no WAL and is one file.

It is written as `<id>.db.tmp`, synced and then renamed. A file under its final name is therefore always whole.

## The row

`draft` in `workspace.db`. The row decides: a file without one means nothing.

| Column | |
|---|---|
| `id` | Names the file. It is also the id of a hidden step (`origin` system, `state` undone) whose journal keeps what was taken out of the workspace, one line per row. The file may get lost, so it must not be the only place. |
| `step_id` | The step the draft belongs to. |
| `state` | `building` or `previewing`. Only a draft in `previewing` can be committed or rejected. |
| `revision` | Counts the previews, from 1. |
| `scope` | `["folder", id]` or `["list", id]` for a draft of a part, otherwise NULL. |
| `created_at` | |

There is no column for the version of the schema, because no draft outlives a migration.

## The commit

Only the difference between the two ends counts: one line per row the draft left different, with the columns that differ.
A folder the draft made and deleted again, or a title it changed there and back, is not in it.

1. A column the draft changed must still have the value the draft found. Other columns of the row do not matter, they stay
   as the person left them. A row the draft deletes must be unchanged as a whole, or gone: what the person has deleted
   themselves is as the draft wants it. Only a note that was merged into another one must still be there, or the yes
   would bring its words back.
2. The lines are written: folders before what lies in them, deletions last. What moved goes behind the same neighbour as in
   the draft. `position` and `modified_at` alone are never a conflict.
3. The result has to keep the rules of the workspace: references, unique names, no circles, sections and subtasks in the
   list of their item.
4. The row in `draft` and its hidden step go in the same transaction, the file after it.

The step of a yes is the latest one from then on, also when the person had made all the changes themselves and nothing was
left to write: "undo" then finds nothing to take back there and does not reach the request before.

Undo uses the same code for 1 to 3. Two things differ. A commit does not leave a deleted tag out but refuses, because the
person has said yes to a note that has it. And a row's `modified_at` is the time it was changed in the draft, or that of
the person's change if that is later.

A refusal is `draft_conflicts` with one entry per row, up to 20, and the number of all. An entry has the table, the id,
the present name and the reason (`Reason::code`). What only follows from another entry is left out, and a link to a tag goes
by its note or item. The draft stays, and the same yes works once the way is free.

How far a reminder has come (`state`, `next_at`, `snoozed_until`) is never a conflict either: it goes on ringing while the
preview waits. `REMINDERS.md` says what the yes makes of that.

## Reminders do not wait

"Remind me of the stove in ten minutes, and tidy up my notes": a preview may stay open for hours, so a reminder counts at
once, like a timer. What a step sets, moves, renames or puts off is written into the workspace when it is said, and into the
draft as well, where the rest of the step goes on with it. The code is in `draft/standing.rs`.

- What the step has set **before the draft** stays in the workspace when the rest is taken out. What it sets **while the
  draft is built** goes through `edit_at_once`: both files, or none when one of them refuses.
- **Deleting** waits. `edit_at_once` answers `draft_needed` for that, as for everything that is no reminder, and the call then
  belongs into the draft. The reminder rings until the yes, and the yes has to name it.
- **A no** leaves the reminders. `undo` takes them back with their step. Nothing of them comes back when a draft ends
  without a decision, because nothing was away.
- **What only the draft has** the workspace cannot point at. A reminder about a list the draft has made stands without it
  until the yes, called like it. One that counts from a due time that is another one in the draft, or from an item only the
  draft has, stands at the fixed moment that this makes. The yes brings the reference and the counting; after a no the
  reminder stays without them. That is no new time, so one that has rung or was put off meanwhile does not begin again.
- **What only follows** from a change in the draft waits with that: an item that is done or moved in the draft silences or moves
  its reminders with the yes.
- **What the person does** with such a reminder while the draft is open counts (`draft/by_hand.rs`). One they delete stays
  deleted and is no conflict. A name or a time they give it stays with the yes, which then only brings what it is about. The next
  `edit_at_once` begins with the reminder as they have made it, so "ten after all" sets ten again although the draft never
  knew another time.
- What was set **in the draft alone**, by a call that also changed something else, waits and is in the preview. The next
  `edit_at_once` that speaks of the reminder brings that along.
- The workspace is committed before the file of the draft. If that then fails, as on a full disk, the call reports an error
  although the reminder is there, and a second try adds another one.
- In a draft of a part, a reminder about something the draft does not hold is written into the workspace alone.

## Without a decision

When a draft ends and the person has not said yes or no, what its step had changed before comes back, as a step that can
be undone. This takes what it can get: a row the person has changed since stays as it is, what needs that row stays out with
it, and the rest comes back. Writing it back and deleting the row in `draft` are one transaction, so after a crash it
happens once.

`abort_draft` returns the names of what came back and what did not. In the other cases nobody is there to be told, so a
notice waits in `meta` (`draft_notices`) until `forget_draft_notices`:

| `Why` | |
|---|---|
| `interrupted` | The app ended while the draft was `building`. |
| `lost` | The file of a preview is missing or damaged. |
| `outdated` | A migration changed the tables. The draft ends in the transaction of the migration, after its scripts: they bring the images in the journal along, the hidden step's too. |

A change that did not come back is only named. Its text is not kept.

## Clean-up

Once per process and directory, at the first `Workspace::open`; `begin_draft` waits until it is done. A draft that is
`building` or has lost its file ends as above; then every file in `drafts/` that belongs to no row is deleted. A second
`Workspace` in the same process leaves a draft that is being built alone. A second process would not: only one may open the
file. If the clean-up fails, the workspace opens all the same, and the next draft tries again before it begins.

## Without a draft

`edit_directly(step, f)` is `edit` for a change that the person has seen no preview of. It answers `draft_needed` and keeps
nothing of the change when

- the step would have changed more than **3** rows that were there before it. The change is made, counted and rolled back,
  so what a call would touch need not be guessed. Counted is what the whole step has changed, each row once: title, text,
  folder, list, section, parent, tags (as a change of the note or the item), pin, fields of an item, deletion. New rows,
  ticks and the manual order are not counted, nor are subtasks that go along when their item moves to another list, nor
  reminders, unless one is deleted and what it was about is not;
- `note::replace` gets an old passage of more than **1,024 bytes**, about a paragraph or two, or of more than half of the
  text. The half does not matter in a text of up to **200 characters**: a preview for "Milch" to "Hafermilch" would only
  be in the way, and undo takes it back;
- `note::rewrite` is called;
- `notes::merge` is called, also with `edit`: only a draft remembers what went where.

The three numbers are proposals that nothing has tested yet; the eval of package 2.2b checks them. The answer to `draft_needed`
is always the same: `begin_draft`, then the same change in the draft.

## What a yes deletes

`deletions` names every row that was there before the step and is gone after the yes. With any of them the draft is of
the class `delete` and the yes has to name the deletion, otherwise it is of the class `act`. A tag taken from something
that stays is no deletion, nor is a reminder that goes with what it is about.

A merged note is none either, as long as its title and its text, as they were before the step, stand word for word in the
note it went into. If that one was merged too, the next one counts, and so on. The table `merged` in the draft's file has
the way; `workspace.db` does not know it, because after the yes nobody asks. Blanks around the text do not matter, and a
word does not stand in a longer one. The title may be the one of the note it went into. When a later change of the draft
drops or rewrites some of it, the note is a deletion again.

The note that took others in is held to the same, because to the person it is all the same which one went into which: when
its own title or text from before the step no longer stands in it, `deletions` names it, although the note stays. A note
that took nothing in may be rewritten freely, that is a change. Only a note that had text and has none any more is named
like a note that took others in and lost words: nothing of what the person wrote is left in it.

## What the person sees

`diff` has one row for each folder, note, list, section, item, reminder, tag and place that is another one after the
yes, and the counts per table. It is worked out from the draft's file alone, so what the person has changed meanwhile is
not in it; the commit checks that.

- **Order:** the tree as it is in the draft, by the manual order. What is gone stands where it was. Whatever a row lies in
  comes first, if it is listed at all: `path` has the names either way.
- **Kinds:** added, removed, merged (with the note it went into) or kept. A kept row has moved, changed or both and is
  one row. `from` is the old path, if it lay in something else.
- **`loses`** marks a kept note that took others in and lost words of its own. Together with the removed rows these are what
  `deletions` names.
- **Not listed** is what only follows: the notes in a folder that moved, the subtasks of an item that changed its list,
  the notes that carried a tag that is gone, the reminders of something that is gone or due at another time. The same
  goes for a row that looks as before.
- **Values:** `was` and `now` have the columns that differ, a place by its name. Tags given and taken are names.
- **Text:** the row only has the number of lines that differ. `compare` gives them when the person opens the row: line by
  line, the words that differ marked, three lines around each change. How a line ends is no difference. If that takes more
  than **300 ms**, the answer is both texts as they are. Counting for all rows takes **500 ms** at most; after that a
  number may be too high.
- A row that was moved away and back counts as moved.
- **Reminders that are set already** are in `done`, not among the rows and not in the counts: the yes does not decide about
  them. For one that was put off, `was` and `now` have `snoozed_until`. One that the draft deletes again is a removed row
  instead, and one that the draft changes further has a row besides.
- In a draft of a part, `unchanged` counts only what the draft knows in full.

## A part of the workspace

Above the limit below, a draft holds one folder with everything under it, or one list (`near` says which). It also has all
folders, lists, sections, tags and places, so that things can move out of the part, and the rows the step changed before.
Reminders come with the note or the item they are about; those of a list or of nothing are always there.
The table `outside` in its file names what it does not know in full.

- Changing, moving or deleting something outside, or reading what lies in it, returns `draft_scope`. A query of its own that
  lists the content of a folder or a list calls `Reader::require_known` first, or it would show a full folder as empty.
- What moves to a place outside goes last there, also when the draft put it first, because it does not know the others. Only
  in front of a row the step had touched before does it keep its place. An order the step had changed there before the
  draft stays as it was, and what left such a place and came back has its old place again.
- The search finds only what is in the part. An overview counts nothing for a list or a folder outside, so a 0 there means
  that nobody looked (`lists::overview`, `notes::contents`).

## Not possible

- Writing `meta` (`draft_meta`), because it is not journaled. The folder for offline notes is known by an id in there: when
  a tool needs it and it is missing, it has to be made in the workspace before the draft begins.
- Drafts of a workspace in memory.

## Codes

`DraftFault::code`:

| Code | |
|---|---|
| `draft_exists` | There is a draft already; also when its step is to be undone or to change the workspace beside it. |
| `draft_needed` | Nothing was changed, because the change needs a draft (`edit_directly`, `notes::merge`). |
| `draft_failed` | No draft was made, the person has changed the rows named. |
| `draft_scope` | The draft does not hold this part. Also when one `edit_at_once` changes a reminder in the part and one outside. |
| `too_large` | Also the folder or the list alone is above the limit, or none was named. |
| `no_space` | The disk is full. Nothing has changed. |
| `draft_gone` | It was decided or has ended. |
| `draft_state` | It is being built although the call needs a preview, or the other way round, or the preview is another revision. |
| `draft_lost` | The file is missing or damaged. |
| `draft_meta` | See above. |
| `draft_conflicts` | Nothing was committed, the rows named are in the way. |

## Numbers

Up to **64 MiB** of data (`Limits`, the bytes of all values) a draft holds everything. Measured on 2026-12-23 on a server
processor (Xeon, 2.1 GHz), release build, notes with invented text in 40 folders and 500 items, three runs each:

| Text | Copy | File | Commit of 40 moves |
|---|---|---|---|
| 1,000 notes of 2 KB | 0.5 s | 10 MiB | 6 to 7 ms |
| 16 MiB (8,000 notes) | 4.2 to 4.7 s | 79 MiB | 9 to 10 ms |
| 63 MiB (8,000 notes) | 12 to 15 s | 208 MiB | 10 to 60 ms |

Most of the time and of the file is the search index. The first line is what we expect of a person who writes a lot. The
limit is 30 times that; at the limit a copy takes long, but nobody waits for it to read or write, and it is still smaller
than what such a workspace takes itself (276 MiB). A phone will be slower; package 2.2d measures there and may lower the
limit.

## What the agent does with it

The tools reach the workspace through one place, `Access` in `crates/iris-skills/src/workspace.rs`. While the step builds a
draft, every look and every change of its tools goes there, and each result of a change says `"preview": true`. Other
requests go on with the workspace. Nothing of this happens while the host does not show drafts (`Engine::set_previews`),
nor for a sentence that is answered without the model.

A draft begins

- with the tool `entry.draft`;
- before a call of a tool with `preview = true` in `module.toml`;
- when any other call answers `draft_needed`: all of them run with `edit_directly`, those that set reminders with
  `edit_at_once`, which is the same as long as there is no draft.

The order is fixed: make the inbox if there is none, because a draft cannot; `begin_draft`; run the call in the draft, for
the second time if it has answered `draft_needed`. Watchers of the workspace hear of what was taken back, so the app plans
its alarms anew. When `begin_draft` fails, the call does not run, and the model says what was done and what was not. When
the workspace is too large, the draft holds the folder that the call is about.

`proposal` in `crates/iris-skills` says what a draft comes to: the sentence for the question, the words a yes needs when
something is deleted, and the facts for the model, which has at most ten titles of each sort and never gets the whole diff.

When the turn ends with an answer, `freeze_draft` and the question follow; a draft with an empty `diff` is rejected at once.
Every other end calls `abort_draft`, in one place for all of them (`Building` in `crates/iris-agent/src/agent/draft.rs`, a
guard that also works when the app throws). When even that fails, because the file is busy, the next turn does it first. The
step stays open until the decision. What the app gets is in `docs/AI_INTEGRATION.md`, "Drafts".

While the step builds a draft, a tool outside the workspace that needs a confirmation of its own is refused with
`draft_confirming`: one question at a time, the model asks after the decision. Every other tool runs at once and is listed
as done in the preview, together with `Diff::done`. After an `edit_at_once` the app has alarms to plan (`changed`). Later requests are not held back.
