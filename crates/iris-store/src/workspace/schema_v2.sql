-- workspace.db, version 2: the draft of a larger rebuild (docs/adr/0009, decision 5; DRAFTS.md of this crate).
--
-- The draft itself is a file of its own; this row says that it counts. `id` is also the id of the step whose journal
-- keeps what `step_id` had changed before the draft began: one line per row, `before` being the state that was withdrawn.
CREATE TABLE draft(
    id TEXT PRIMARY KEY NOT NULL REFERENCES step(id) ON DELETE RESTRICT,
    step_id TEXT NOT NULL REFERENCES step(id) ON DELETE RESTRICT,
    state TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0,
    -- '["folder", id]' or '["list", id]' for a draft of that part, NULL for one of everything
    scope TEXT,
    created_at INTEGER NOT NULL,
    CONSTRAINT draft_state CHECK (state IN ('building', 'previewing')),
    CONSTRAINT draft_scope CHECK (scope IS NULL OR json_valid(scope))
) STRICT;
-- one at a time
CREATE UNIQUE INDEX draft_single ON draft((1));
