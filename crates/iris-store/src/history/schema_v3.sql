-- history.db, version 3: topics that are taken up again, and runs that fail (package J6a3).

-- How often the run after the conversation got no usable answer. A message that comes sets it back.
ALTER TABLE conversation ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0
    CONSTRAINT conversation_attempts CHECK (attempts >= 0);
-- The run that summed it up read about another topic in which somebody else's words may be repeated. Then its own summary may
-- repeat them too, although no message of this conversation does.
ALTER TABLE conversation ADD COLUMN read_others INTEGER NOT NULL DEFAULT 0
    CONSTRAINT conversation_read_others CHECK (read_others IN (0, 1));

-- The person took the conversation out of a topic. A run then files it nowhere: it would undo that.
ALTER TABLE conversation ADD COLUMN unfiled INTEGER NOT NULL DEFAULT 0
    CONSTRAINT conversation_unfiled CHECK (unfiled IN (0, 1));

-- That the conversation that goes on has taken up a topic, so the model gets to know what was said about it. The row goes
-- when the conversation ends, so there is at most one. `id` is new each time. `topic_before` and `conversation_before` are
-- where to go back to: the topic it belonged to, and the conversation that ended for it. `receiver` is the provider the
-- person agreed to, NULL when nobody was asked. `told` are the providers who knew the topic at that moment, a JSON array: what
-- the person agreed to pass on was said with these, and not with one whose conversation is moved there later.
CREATE TABLE taken_up(
    conversation_id TEXT PRIMARY KEY NOT NULL REFERENCES conversation(id) ON DELETE CASCADE,
    id TEXT UNIQUE NOT NULL,
    taken_by TEXT NOT NULL,
    receiver TEXT,
    told TEXT NOT NULL,
    topic_before TEXT REFERENCES topic(id) ON DELETE SET NULL,
    conversation_before TEXT REFERENCES conversation(id) ON DELETE SET NULL,
    CONSTRAINT taken_up_by CHECK (taken_by IN ('person', 'model')),
    CONSTRAINT taken_up_receiver CHECK (length(receiver) >= 1),
    CONSTRAINT taken_up_told CHECK (json_type(told) = 'array')
) STRICT;
