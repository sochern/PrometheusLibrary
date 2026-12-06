-- Prometheus Library – 2. migráció
--
-- 1. Unicode-barát olvasókeresés (FTS5). Az SQLite `LOWER()` és `LIKE` csak az
--    ASCII karaktereket kezeli kis/nagybetű-függetlenül, ezért a cirill és az
--    ékezetes magyar neveket ("Ковальчук", "Őri Ágnes") nem lehetett
--    kisbetűs kereséssel megtalálni. Az FTS5 `unicode61` tokenizere ezt helyesen kezeli.
-- 2. A könyvek FTS-triggere csak a keresett oszlopok módosításakor fusson
--    (kölcsönzéskor/visszavételkor a státuszváltás ne indexeljen újra).
-- 3. Adatbázis-szintű védelem: egy példány egyszerre csak egy aktív kölcsönzésben lehet.

------------------------------------------------------------------------------
-- 1. Olvasók FTS5 indexe
------------------------------------------------------------------------------
CREATE VIRTUAL TABLE IF NOT EXISTS members_fts USING fts5 (
    card_number,
    full_name,
    email,
    phone,
    content = 'members',
    content_rowid = 'id',
    tokenize = "unicode61 remove_diacritics 2"
);

CREATE TRIGGER IF NOT EXISTS trg_members_fts_insert
AFTER INSERT ON members
BEGIN
    INSERT INTO members_fts (rowid, card_number, full_name, email, phone)
    VALUES (new.id, new.card_number, new.full_name, new.email, new.phone);
END;

CREATE TRIGGER IF NOT EXISTS trg_members_fts_delete
AFTER DELETE ON members
BEGIN
    INSERT INTO members_fts (members_fts, rowid, card_number, full_name, email, phone)
    VALUES ('delete', old.id, old.card_number, old.full_name, old.email, old.phone);
END;

CREATE TRIGGER IF NOT EXISTS trg_members_fts_update
AFTER UPDATE OF card_number, full_name, email, phone ON members
BEGIN
    INSERT INTO members_fts (members_fts, rowid, card_number, full_name, email, phone)
    VALUES ('delete', old.id, old.card_number, old.full_name, old.email, old.phone);
    INSERT INTO members_fts (rowid, card_number, full_name, email, phone)
    VALUES (new.id, new.card_number, new.full_name, new.email, new.phone);
END;

-- A már meglévő olvasók beindexelése.
INSERT INTO members_fts (members_fts) VALUES ('rebuild');

------------------------------------------------------------------------------
-- 2. A könyvek FTS-triggere csak releváns oszlopváltozásra fusson
------------------------------------------------------------------------------
DROP TRIGGER IF EXISTS trg_books_fts_update;

CREATE TRIGGER trg_books_fts_update
AFTER UPDATE OF title, author, isbn, location_code, publisher, note ON books
BEGIN
    INSERT INTO books_fts (books_fts, rowid, title, author, isbn, location_code, publisher, note)
    VALUES ('delete', old.id, old.title, old.author, old.isbn, old.location_code, old.publisher, old.note);
    INSERT INTO books_fts (rowid, title, author, isbn, location_code, publisher, note)
    VALUES (new.id, new.title, new.author, new.isbn, new.location_code, new.publisher, new.note);
END;

------------------------------------------------------------------------------
-- 3. Egy példányhoz legfeljebb egy aktív (vissza nem hozott) kölcsönzés
------------------------------------------------------------------------------
CREATE UNIQUE INDEX IF NOT EXISTS idx_loans_one_active_per_book
    ON loans (book_id)
    WHERE returned_at IS NULL;
