-- history.db, version 2 (docs/adr/0009, decision 8; package J6a2).

-- `answers` of an answer is the place of the message of the person it answers, so that what two windows say at once
-- is not mixed up. `local`: the line stays on the phone, so no model reads the answer or what it answers. `marks` is
-- the host's: names, as a JSON list, of what an answer holds. The store does not look into them.
ALTER TABLE message ADD COLUMN answers INTEGER;
ALTER TABLE message ADD COLUMN local INTEGER NOT NULL DEFAULT 0 CONSTRAINT message_local CHECK (local IN (0, 1));
ALTER TABLE message ADD COLUMN marks TEXT;
CREATE INDEX message_answers ON message(answers) WHERE answers IS NOT NULL;
