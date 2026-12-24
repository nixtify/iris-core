-- workspace.db, version 4: reminders (docs/adr/0009, decision 4; REMINDERS.md of this crate).
--
-- What a person sets: `title`, what it is about, when it rings (a day and a time, or so many minutes before the item is
-- due) and how it repeats. What only the store writes: `state`, `next_at` and `snoozed_until`.
--
-- Three columns say what it is about, and not a kind and an id, so that SQLite keeps the reference like every other.
CREATE TABLE reminder(
    id TEXT PRIMARY KEY NOT NULL,
    -- NULL: it is called like what it is about, also after that got another name
    title TEXT,
    task_id TEXT REFERENCES task(id) ON DELETE RESTRICT,
    list_id TEXT REFERENCES list(id) ON DELETE RESTRICT,
    note_id TEXT REFERENCES note(id) ON DELETE RESTRICT,
    -- the first time it rings, as the person said it; the time stays the wish where the clocks skip it
    date TEXT,
    time TEXT,
    zone TEXT,
    -- instead of these: minutes from when the item is due, 0 or less
    offset_min INTEGER,
    repeat TEXT NOT NULL DEFAULT '',
    -- open: rings at `next_at`. held: would, but its item is done. over: has rung, or the person is done with it
    state TEXT NOT NULL,
    next_at INTEGER NOT NULL,
    -- rings then too, whether it is open or over
    snoozed_until INTEGER,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CONSTRAINT reminder_title CHECK (CASE WHEN title IS NULL THEN coalesce(task_id, list_id, note_id) IS NOT NULL
        ELSE length(title) BETWEEN 1 AND 500 END),
    CONSTRAINT reminder_task_id CHECK ((task_id IS NOT NULL) + (list_id IS NOT NULL) + (note_id IS NOT NULL) <= 1),
    CONSTRAINT reminder_date CHECK (CASE WHEN date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
        THEN date(date) IS date ELSE date IS NULL END),
    CONSTRAINT reminder_time CHECK ((time IS NULL) = (date IS NULL) AND (time IS NULL
        OR time GLOB '[01][0-9]:[0-5][0-9]' OR time GLOB '2[0-3]:[0-5][0-9]'
        OR time GLOB '[01][0-9]:[0-5][0-9]:[0-5][0-9]' OR time GLOB '2[0-3]:[0-5][0-9]:[0-5][0-9]')),
    CONSTRAINT reminder_zone CHECK ((zone IS NULL) = (date IS NULL)),
    CONSTRAINT reminder_offset_min CHECK ((offset_min IS NULL) = (date IS NOT NULL)
        AND (offset_min IS NULL OR (task_id IS NOT NULL AND offset_min BETWEEN -527040 AND 0))),
    CONSTRAINT reminder_repeat CHECK (repeat = '' OR (offset_min IS NULL AND (repeat IN ('daily', 'weekdays', 'weekly')
        OR (repeat GLOB 'days:[1-7]*' AND substr(repeat, 6) NOT GLOB '*[^1-7,]*')))),
    CONSTRAINT reminder_state CHECK (state IN ('open', 'held', 'over'))
) STRICT;
CREATE INDEX reminder_task ON reminder(task_id);
CREATE INDEX reminder_list ON reminder(list_id);
CREATE INDEX reminder_note ON reminder(note_id);
