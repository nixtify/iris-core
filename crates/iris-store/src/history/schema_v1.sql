-- history.db, version 1 (docs/adr/0009, decision 8).
--
-- The CHECKs are named; the name is what a refused write reports. Nothing is journaled here: what is deleted is gone.

-- `title` is NULL until somebody gives one, and again when what the model made it from was deleted. `named_by_user`
-- says that the person gave it; then only the person changes it.
CREATE TABLE topic(
    id TEXT PRIMARY KEY NOT NULL,
    title TEXT,
    named_by_user INTEGER NOT NULL DEFAULT 0,
    summary TEXT,
    pinned INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    last_active_at INTEGER NOT NULL,
    CONSTRAINT topic_title CHECK (length(title) BETWEEN 1 AND 80),
    CONSTRAINT topic_named_by_user CHECK (named_by_user IN (0, 1) AND (named_by_user = 0 OR title IS NOT NULL)),
    CONSTRAINT topic_summary CHECK (length(summary) BETWEEN 1 AND 4000),
    CONSTRAINT topic_pinned CHECK (pinned IN (0, 1)),
    CONSTRAINT topic_archived CHECK (archived IN (0, 1))
) STRICT;

-- `receiver` is the provider the conversation was held with, NULL while everything stayed on the device. `processed` is
-- about the run after the conversation, which files and sums it up. `revision` counts what such a run must not miss while
-- it waits for the model: a message that came, a move to another topic, and whatever was deleted, here or elsewhere.
CREATE TABLE conversation(
    id TEXT PRIMARY KEY NOT NULL,
    topic_id TEXT REFERENCES topic(id) ON DELETE RESTRICT,
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    summary TEXT,
    receiver TEXT,
    processed TEXT NOT NULL DEFAULT 'open',
    revision INTEGER NOT NULL DEFAULT 0,
    CONSTRAINT conversation_summary CHECK (length(summary) BETWEEN 1 AND 4000),
    CONSTRAINT conversation_receiver CHECK (length(receiver) >= 1),
    CONSTRAINT conversation_processed CHECK (processed IN ('open', 'done', 'given_up')
        AND (processed = 'open' OR ended_at IS NOT NULL))
) STRICT;
CREATE INDEX conversation_topic ON conversation(topic_id);
-- at most one goes on at a time
CREATE UNIQUE INDEX conversation_running ON conversation((ended_at IS NULL)) WHERE ended_at IS NULL;

-- `place` is the order of everything ever said and the fixed point for reading page by page. AUTOINCREMENT never gives
-- a number twice, also not the one of a deleted message. `omitted` says why a `result`, or the text of an answer of the phone, is not here.
CREATE TABLE message(
    place INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT UNIQUE NOT NULL,
    conversation_id TEXT NOT NULL REFERENCES conversation(id) ON DELETE RESTRICT,
    seq INTEGER NOT NULL,
    at INTEGER NOT NULL,
    role TEXT NOT NULL,
    source TEXT NOT NULL,
    text TEXT NOT NULL,
    tool_calls TEXT,
    action TEXT,
    result TEXT,
    omitted TEXT,
    shown INTEGER NOT NULL,
    informed INTEGER,
    state TEXT NOT NULL,
    UNIQUE (conversation_id, seq),
    CONSTRAINT message_role CHECK (role IN ('user', 'assistant', 'tool')),
    CONSTRAINT message_source CHECK (source IN ('model', 'phone', 'person') AND (role = 'user') = (source = 'person')),
    -- what a tool gave back belongs into `result`, where the rules for what is not kept apply
    CONSTRAINT message_text CHECK (role <> 'tool' OR text = ''),
    CONSTRAINT message_tool_calls CHECK (json_valid(tool_calls)),
    -- without the action nobody could tell whether its result may be kept
    CONSTRAINT message_action CHECK (action IS NOT NULL OR (role <> 'tool' AND result IS NULL AND omitted IS NULL)),
    CONSTRAINT message_result CHECK (json_valid(result)),
    CONSTRAINT message_omitted CHECK (omitted IS NULL OR (omitted IN ('private', 'too_large', 'foreign') AND result IS NULL)),
    CONSTRAINT message_shown CHECK (shown IN (0, 1)),
    CONSTRAINT message_informed CHECK (informed IN (0, 1)),
    CONSTRAINT message_state CHECK (state IN ('complete', 'aborted', 'failed'))
) STRICT;

-- For the search over all conversations (package E1). The index leaves out the characters nobody sees, as the one of the
-- workspace does (`workspace/schema_v3.sql`), or a word with one inside would not be found.
CREATE VIEW message_words AS SELECT place,
        replace(replace(replace(replace(replace(replace(replace(replace(text, char(0xAD), ''), char(0x200B), ''), char(0x200C), ''), char(0x200D), ''), char(0x200E), ''), char(0x200F), ''), char(0x2060), ''), char(0xFEFF), '') AS text
    FROM message;

-- A message is written once and never changed, so there is no trigger for an update. Nor is there one for a deletion:
-- that depends on how many go at once (`Writer::drop_messages`). Without 'secure-delete' the index would only note that a
-- text is gone and keep its pieces until some later merge.
CREATE VIRTUAL TABLE message_fts USING fts5(
    text, content='message_words', content_rowid='place', tokenize='trigram remove_diacritics 1');
INSERT INTO message_fts(message_fts, rank) VALUES ('secure-delete', 1);
CREATE TRIGGER message_fts_insert AFTER INSERT ON message BEGIN
    INSERT INTO message_fts(rowid, text) SELECT place, text FROM message_words WHERE place = new.place;
END;

-- A row for each deletion, until its text is gone from the free parts of the file as well (`History::write`).
CREATE TABLE traces(
    id INTEGER PRIMARY KEY AUTOINCREMENT
) STRICT;
