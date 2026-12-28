-- history.db, version 4: answers that were interrupted (conversation mode, package K4).

-- How many letters and digits of an answer's text the person heard before they interrupted it; NULL: all of it. A model that
-- reads the conversation gets no more of that answer than this.
ALTER TABLE message ADD COLUMN heard INTEGER CONSTRAINT message_heard CHECK (heard >= 0);
