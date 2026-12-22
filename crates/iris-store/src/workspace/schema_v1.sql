-- workspace.db, version 1 (docs/adr/0009, decisions 2, 3 and 5).
--
-- `doc` is each searchable table's rowid under a name of its own: VACUUM may renumber a rowid without one, and the
-- search index refers to it. It is not part of a row's image in the journal.
-- The CHECKs are named; the name is what a refused write reports.
-- Not here yet: `reminder` (package 2.6) and `draft` (package 2.2), each with a migration.

CREATE TABLE folder(
    id TEXT PRIMARY KEY NOT NULL,
    parent_id TEXT REFERENCES folder(id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    position INTEGER NOT NULL,
    sort TEXT NOT NULL DEFAULT 'manual',
    sort_desc INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CONSTRAINT folder_name CHECK (length(name) BETWEEN 1 AND 80 AND instr(name, '/') = 0),
    CONSTRAINT folder_sort CHECK (sort IN ('manual', 'name', 'created', 'modified')),
    CONSTRAINT folder_sort_desc CHECK (sort_desc IN (0, 1))
) STRICT;
CREATE INDEX folder_siblings ON folder(parent_id, position);

CREATE TABLE note(
    doc INTEGER PRIMARY KEY,
    id TEXT UNIQUE NOT NULL,
    folder_id TEXT REFERENCES folder(id) ON DELETE RESTRICT,
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    pinned INTEGER NOT NULL DEFAULT 0,
    position INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CONSTRAINT note_title CHECK (length(title) BETWEEN 1 AND 200),
    CONSTRAINT note_pinned CHECK (pinned IN (0, 1))
) STRICT;
CREATE INDEX note_siblings ON note(folder_id, position);

CREATE TABLE tag(
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    color TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CONSTRAINT tag_name CHECK (length(name) BETWEEN 1 AND 40)
) STRICT;

CREATE TABLE note_tag(
    note_id TEXT NOT NULL REFERENCES note(id) ON DELETE RESTRICT,
    tag_id TEXT NOT NULL REFERENCES tag(id) ON DELETE RESTRICT,
    PRIMARY KEY (note_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX note_tag_tag ON note_tag(tag_id);

CREATE TABLE list(
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    color TEXT NOT NULL DEFAULT '',
    position INTEGER NOT NULL,
    sort TEXT NOT NULL DEFAULT 'manual',
    sort_desc INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CONSTRAINT list_name CHECK (length(name) BETWEEN 1 AND 80),
    CONSTRAINT list_sort CHECK (sort IN ('manual', 'due', 'priority', 'title', 'created')),
    CONSTRAINT list_sort_desc CHECK (sort_desc IN (0, 1))
) STRICT;

CREATE TABLE section(
    id TEXT PRIMARY KEY NOT NULL,
    list_id TEXT NOT NULL REFERENCES list(id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    position INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CONSTRAINT section_name CHECK (length(name) BETWEEN 1 AND 80)
) STRICT;
CREATE INDEX section_siblings ON section(list_id, position);

CREATE TABLE place(
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    address TEXT NOT NULL DEFAULT '',
    lat REAL,
    lon REAL,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CONSTRAINT place_name CHECK (length(name) >= 1),
    CONSTRAINT place_coordinates CHECK ((lat IS NULL) = (lon IS NULL)
        AND (lat IS NULL OR (lat BETWEEN -90 AND 90 AND lon BETWEEN -180 AND 180)))
) STRICT;

CREATE TABLE task(
    doc INTEGER PRIMARY KEY,
    id TEXT UNIQUE NOT NULL,
    list_id TEXT NOT NULL REFERENCES list(id) ON DELETE RESTRICT,
    section_id TEXT REFERENCES section(id) ON DELETE RESTRICT,
    parent_id TEXT REFERENCES task(id) ON DELETE RESTRICT,
    title TEXT NOT NULL,
    description TEXT,
    due_date TEXT,
    due_time TEXT,
    due_zone TEXT,
    priority INTEGER NOT NULL DEFAULT 0,
    place_id TEXT REFERENCES place(id) ON DELETE RESTRICT,
    completed_at INTEGER,
    position INTEGER NOT NULL,
    quantity REAL,
    unit TEXT,
    remark TEXT,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CONSTRAINT task_title CHECK (length(title) BETWEEN 1 AND 500),
    -- date() brings a day that does not exist into another form. The pattern comes first, in a CASE, because date()
    -- also knows words such as 'now', which a CHECK answers with an error of its own.
    CONSTRAINT task_due_date CHECK (CASE WHEN due_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
        THEN date(due_date) IS due_date ELSE due_date IS NULL END),
    CONSTRAINT task_due_time CHECK (due_time IS NULL OR (due_date IS NOT NULL
        AND (due_time GLOB '[01][0-9]:[0-5][0-9]' OR due_time GLOB '2[0-3]:[0-5][0-9]'))),
    CONSTRAINT task_due_zone CHECK ((due_time IS NULL) = (due_zone IS NULL)),
    CONSTRAINT task_priority CHECK (priority BETWEEN 0 AND 3),
    CONSTRAINT task_quantity CHECK (quantity > 0),
    CONSTRAINT task_unit CHECK (length(unit) <= 20),
    CONSTRAINT task_remark CHECK (length(remark) <= 200)
) STRICT;
CREATE INDEX task_siblings ON task(list_id, section_id, position);
CREATE INDEX task_children ON task(parent_id, position);
CREATE INDEX task_section ON task(section_id);
CREATE INDEX task_place ON task(place_id);

CREATE TABLE task_tag(
    task_id TEXT NOT NULL REFERENCES task(id) ON DELETE RESTRICT,
    tag_id TEXT NOT NULL REFERENCES tag(id) ON DELETE RESTRICT,
    PRIMARY KEY (task_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX task_tag_tag ON task_tag(tag_id);

-- Search. Trigrams find parts of words ("milch" in "Hafermilch"); the triggers keep the index in step with every
-- write, undo included. An update that leaves the indexed columns out of its SET does not touch the index.
CREATE VIRTUAL TABLE note_fts USING fts5(
    title, body, content='note', content_rowid='doc', tokenize='trigram remove_diacritics 1');
CREATE TRIGGER note_fts_insert AFTER INSERT ON note BEGIN
    INSERT INTO note_fts(rowid, title, body) VALUES (new.doc, new.title, new.body);
END;
CREATE TRIGGER note_fts_delete AFTER DELETE ON note BEGIN
    INSERT INTO note_fts(note_fts, rowid, title, body) VALUES ('delete', old.doc, old.title, old.body);
END;
CREATE TRIGGER note_fts_update AFTER UPDATE OF title, body ON note BEGIN
    INSERT INTO note_fts(note_fts, rowid, title, body) VALUES ('delete', old.doc, old.title, old.body);
    INSERT INTO note_fts(rowid, title, body) VALUES (new.doc, new.title, new.body);
END;

CREATE VIRTUAL TABLE task_fts USING fts5(
    title, description, remark, content='task', content_rowid='doc', tokenize='trigram remove_diacritics 1');
CREATE TRIGGER task_fts_insert AFTER INSERT ON task BEGIN
    INSERT INTO task_fts(rowid, title, description, remark)
        VALUES (new.doc, new.title, new.description, new.remark);
END;
CREATE TRIGGER task_fts_delete AFTER DELETE ON task BEGIN
    INSERT INTO task_fts(task_fts, rowid, title, description, remark)
        VALUES ('delete', old.doc, old.title, old.description, old.remark);
END;
CREATE TRIGGER task_fts_update AFTER UPDATE OF title, description, remark ON task BEGIN
    INSERT INTO task_fts(task_fts, rowid, title, description, remark)
        VALUES ('delete', old.doc, old.title, old.description, old.remark);
    INSERT INTO task_fts(rowid, title, description, remark)
        VALUES (new.doc, new.title, new.description, new.remark);
END;

-- Undo. `n` gives the steps an order that a changed clock cannot turn around. `effects` is JSON for what a step did
-- outside this file (entries of the host, restore tokens of the device); it goes over to the undo that takes it back.
-- `undoes` is the step that an undo took back. No foreign key: that step is older and is dropped first, and what is
-- left must still say that it is an undo.
CREATE TABLE step(
    n INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT UNIQUE NOT NULL,
    origin TEXT NOT NULL,
    turn_id TEXT,
    label TEXT NOT NULL,
    at INTEGER NOT NULL,
    state TEXT NOT NULL,
    effects TEXT,
    undoes TEXT,
    CONSTRAINT step_origin CHECK (origin IN ('agent', 'user', 'import', 'system')),
    CONSTRAINT step_state CHECK (state IN ('open', 'kept', 'undone')),
    CONSTRAINT step_effects CHECK (effects IS NULL OR json_valid(effects))
) STRICT;
CREATE INDEX step_undoes ON step(undoes);

-- One row per changed row. `before` and `after` are JSON, NULL where there was no row: the whole row when it came or
-- went, otherwise the columns that changed, with `modified_at` beside them. `moved` marks a change of place in the manual order.
-- `old_group` says among which siblings the row stood until then (the values it shares with them, as a JSON list) and
-- `old_prev` behind which of them (NULL: it was first). Renumbering changes `position` but no place, so it is not marked.
CREATE TABLE journal(
    step_id TEXT NOT NULL REFERENCES step(id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    table_name TEXT NOT NULL,
    row_id TEXT NOT NULL,
    before TEXT,
    after TEXT,
    moved INTEGER NOT NULL DEFAULT 0,
    old_group TEXT,
    old_prev TEXT,
    PRIMARY KEY (step_id, seq)
) STRICT;
CREATE INDEX journal_row ON journal(table_name, row_id);

-- Small facts about the workspace itself, such as the id of the folder new offline notes go to. Not journaled.
CREATE TABLE meta(
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
) STRICT, WITHOUT ROWID;
