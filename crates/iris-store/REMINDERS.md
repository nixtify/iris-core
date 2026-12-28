# Reminders

What the workspace does with reminders on its own. Why they are in the core is in `docs/adr/0009`, decisions 1 and 4. What
a person sets is in `src/reminders/`, when a reminder rings follows in `src/workspace/reminder.rs`. That it rings, with an
alarm, a notification and its buttons, is up to the host.

## The row

| Column | Who writes it | |
|---|---|---|
| `title` | the person | Empty: it is called like what it is about, also after that got another name. |
| `task_id`, `list_id`, `note_id` | the person | What it is about, at most one of them. |
| `date`, `time`, `zone` | the person | The first time it rings, as it was said. |
| `offset_min` | the person | Instead of these: minutes from when the item is due, 0 or less, up to 366 days before. |
| `repeat` | the person | `daily`, `weekdays`, `weekly`, `days:1,3` or empty. Only with a time of its own. |
| `state` | the store | `open`, `held` or `over`, see below. |
| `next_at` | the store | The time that is planned. |
| `snoozed_until` | the store | The time it was put off to. It rings then too. |

The last three are the **course** of a reminder. `Edit::insert` and `Edit::update` refuse them, so nobody can set a course
that does not fit the rest.

| `state` | | Rings at |
|---|---|---|
| `open` | It is still to ring. | the earlier of `next_at` and `snoozed_until` |
| `held` | It would, but its item is done. | never, until the item is open again |
| `over` | It has rung for the last time, or the person is done with it. | `snoozed_until`, if there is one |

`rings_at` and `rings_sql` are this table, once for a row and once for a query.

## What follows from what

- **The time** is a wish in a zone. Where the clocks skip it, the reminder rings that much later on that day and at the
  wished time on the next. The rules for repeating are `next_occurrence` in `iris-core`, as for the reminders of before.
- **A reminder is planned anew** when a column changes that says when it rings. What it was put off to is gone then, and
  one that was over rings again. Another title, or another list or note it is about, changes nothing.
- **A time that is over** is refused (`past`) for one that does not repeat: it would never ring. One that repeats begins with
  the next time ahead.
- **An item that is done** silences its reminders. Open again, those ring that are still ahead; one that repeats goes on
  with its next time, one whose time has passed is over.
- **A due time that moves** takes the reminders along that count from it. Without a due time (`no_due_time`) there cannot be
  one: taking the time from an item deletes them, in the same step.
- **What goes** takes its reminders along: an item, a list or a note. When notes are merged, their reminders go to the note
  they went into and keep the name they had.

All of this happens at the end of the edit (`follow`), so an item that is changed several times in one edit counts once,
and in its step, so one undo takes it all back.

## Ringing

`reminders::due(from, until)` has the times to plan, `from = None` also those that were missed because the phone was off.
After ringing, the host calls `Workspace::rang(id, at)`. It plans the next time and answers it.

- Reporting twice does no harm, and neither does reporting a time that was moved: the answer says that it does not count.
- Several times that were missed are one: a reminder that repeats goes on with the next one after now.
- It is a step of the system. "Take that back" never means it, and it does not use up the 100 steps that are kept.

**Putting off** (`snooze`) and **done** are the person's or the agent's and can be undone. One that does not repeat and is put
off before it has rung rings only at the new time. One that repeats rings at both. Done is about the reminder: the item
stays open, and one that repeats goes on.

A time long past can be due at once: after an undo, after the phone was off, and for a whole list that comes back all at the
same moment. The store sets no limit, because a reminder would be gone without a word then. How it is shown is up to the
host: what is more than about a day late belongs into one silent notification with the old times. For one that repeats,
`due` names the first time that was missed, not the last.

## Undo and drafts

The course is no content. That a reminder has rung, or was put off, is never a conflict (`Left::write` in `replay.rs`),
and it stays when something else about the reminder is taken back. So:

- **Nothing happened since:** the course is exactly as it was before the step, also when that time has passed by now.
  Then the reminder rings at once: late is better than never.
- **It has rung or was put off since** (`gone_on`): its course stays, also when it was deleted after that: it comes back as
  far as it had come, whichever step brings it back. Only when it is to ring at another moment again, or
  repeats in another way (`is_moved`), it is planned anew from now on.
- **Its item has changed since:** what comes back follows it (`catch_up`): the due time as it is now, silent if the item was
  done after the step. A reminder made for an item that was done already goes on ringing.
- **Its item has no due time any more:** the undo or the yes is refused, and the reminder is named (`no_due_time`).

What an undo names (`TakenBack::changes`) leaves out the reminders that only followed: the item is there already.

While a preview waits, the reminders of the workspace go on ringing: `rang` always writes there, never into the draft. What
the step has set is among them, whether before the draft or beside it (`edit_at_once`); `DRAFTS.md`, "Reminders do not
wait", has the rules. In a preview, a reminder stands under what it is about; one that only goes along with something
deleted is not shown.

Reminders do not count for the limit of `edit_directly`, except deleted ones whose item, list or note is not deleted too.
They are for a certain time and cannot wait for a preview.

## From before the workspace

`reminders::import` takes the rows of `entries`. Each keeps its id and the moment it rings next, so an alarm that is
planned stays the same one. Rows that have rung more than **30 days** ago stay behind; one that has still to ring never does, however long its time is
over. A text of more than 500 characters is cut there without a word, the limit the app has set for typing it so far. A
second run adds nothing.

## Not in here

- How many reminders an item may have, and what the model may say to set them: that belongs to the tools (package 2.6b).
- `next_at` is a moment. When a government changes the rules of a zone after a reminder was planned, that one still rings at
  the old moment; one that repeats is right from its next time on.
