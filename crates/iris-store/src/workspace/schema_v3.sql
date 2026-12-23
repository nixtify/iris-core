-- workspace.db, version 3: characters nobody sees no longer hide a word from the search.
--
-- Text copied from a web page may hold soft hyphens and the like within a word ("Donau-dampf-schiff"), and the index
-- then knew only the parts. It now gets the text as these views give it; the notes and items themselves stay as they
-- are. The characters: soft hyphen, zero width space, non-joiner and joiner, the marks for left-to-right and
-- right-to-left, word joiner, byte order mark. Others stand around words and not within them.
--
-- The triggers read the views too, so what leaves the index is always what went in. That is why the old text leaves
-- before a row changes and the new one comes after it.
DROP TRIGGER note_fts_insert;
DROP TRIGGER note_fts_delete;
DROP TRIGGER note_fts_update;
DROP TABLE note_fts;
DROP TRIGGER task_fts_insert;
DROP TRIGGER task_fts_delete;
DROP TRIGGER task_fts_update;
DROP TABLE task_fts;

CREATE VIEW note_words AS SELECT doc,
        replace(replace(replace(replace(replace(replace(replace(replace(title, char(0xAD), ''), char(0x200B), ''), char(0x200C), ''), char(0x200D), ''), char(0x200E), ''), char(0x200F), ''), char(0x2060), ''), char(0xFEFF), '') AS title,
        replace(replace(replace(replace(replace(replace(replace(replace(body, char(0xAD), ''), char(0x200B), ''), char(0x200C), ''), char(0x200D), ''), char(0x200E), ''), char(0x200F), ''), char(0x2060), ''), char(0xFEFF), '') AS body
    FROM note;
CREATE VIEW task_words AS SELECT doc,
        replace(replace(replace(replace(replace(replace(replace(replace(title, char(0xAD), ''), char(0x200B), ''), char(0x200C), ''), char(0x200D), ''), char(0x200E), ''), char(0x200F), ''), char(0x2060), ''), char(0xFEFF), '') AS title,
        replace(replace(replace(replace(replace(replace(replace(replace(description, char(0xAD), ''), char(0x200B), ''), char(0x200C), ''), char(0x200D), ''), char(0x200E), ''), char(0x200F), ''), char(0x2060), ''), char(0xFEFF), '') AS description,
        replace(replace(replace(replace(replace(replace(replace(replace(remark, char(0xAD), ''), char(0x200B), ''), char(0x200C), ''), char(0x200D), ''), char(0x200E), ''), char(0x200F), ''), char(0x2060), ''), char(0xFEFF), '') AS remark
    FROM task;

CREATE VIRTUAL TABLE note_fts USING fts5(
    title, body, content='note_words', content_rowid='doc', tokenize='trigram remove_diacritics 1');
INSERT INTO note_fts(note_fts) VALUES ('rebuild');
CREATE TRIGGER note_fts_insert AFTER INSERT ON note BEGIN
    INSERT INTO note_fts(rowid, title, body) SELECT doc, title, body FROM note_words WHERE doc = new.doc;
END;
CREATE TRIGGER note_fts_delete BEFORE DELETE ON note BEGIN
    INSERT INTO note_fts(note_fts, rowid, title, body) SELECT 'delete', doc, title, body FROM note_words WHERE doc = old.doc;
END;
CREATE TRIGGER note_fts_leave BEFORE UPDATE OF title, body ON note BEGIN
    INSERT INTO note_fts(note_fts, rowid, title, body) SELECT 'delete', doc, title, body FROM note_words WHERE doc = old.doc;
END;
CREATE TRIGGER note_fts_enter AFTER UPDATE OF title, body ON note BEGIN
    INSERT INTO note_fts(rowid, title, body) SELECT doc, title, body FROM note_words WHERE doc = new.doc;
END;

CREATE VIRTUAL TABLE task_fts USING fts5(
    title, description, remark, content='task_words', content_rowid='doc', tokenize='trigram remove_diacritics 1');
INSERT INTO task_fts(task_fts) VALUES ('rebuild');
CREATE TRIGGER task_fts_insert AFTER INSERT ON task BEGIN
    INSERT INTO task_fts(rowid, title, description, remark) SELECT doc, title, description, remark FROM task_words WHERE doc = new.doc;
END;
CREATE TRIGGER task_fts_delete BEFORE DELETE ON task BEGIN
    INSERT INTO task_fts(task_fts, rowid, title, description, remark) SELECT 'delete', doc, title, description, remark FROM task_words WHERE doc = old.doc;
END;
CREATE TRIGGER task_fts_leave BEFORE UPDATE OF title, description, remark ON task BEGIN
    INSERT INTO task_fts(task_fts, rowid, title, description, remark) SELECT 'delete', doc, title, description, remark FROM task_words WHERE doc = old.doc;
END;
CREATE TRIGGER task_fts_enter AFTER UPDATE OF title, description, remark ON task BEGIN
    INSERT INTO task_fts(rowid, title, description, remark) SELECT doc, title, description, remark FROM task_words WHERE doc = new.doc;
END;
