-- Prometheus Library – alapséma (SQLite, FTS5 támogatással)
-- Nyelv: hu / uk / en

PRAGMA foreign_keys = ON;

------------------------------------------------------------------------------
-- 1. Kategóriák (polckód-előtagok, háromnyelvű megnevezéssel)
------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS categories (
    prefix      TEXT PRIMARY KEY NOT NULL,
    name_uk     TEXT NOT NULL,
    name_hu     TEXT NOT NULL,
    name_en     TEXT NOT NULL,
    sort_order  INTEGER NOT NULL DEFAULT 0
);

------------------------------------------------------------------------------
-- 2. Könyvek
------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS books (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    legacy_id         INTEGER,
    title             TEXT NOT NULL,
    author            TEXT,
    publisher         TEXT,
    publish_year      INTEGER,
    publish_date_raw  TEXT,
    page_count        INTEGER,
    illustrator       TEXT,
    isbn              TEXT,
    note              TEXT,
    location_code     TEXT,
    category_prefix   TEXT REFERENCES categories (prefix)
                          ON UPDATE CASCADE ON DELETE SET NULL,
    status            TEXT NOT NULL DEFAULT 'available'
                          CHECK (status IN ('available', 'borrowed', 'damaged', 'lost', 'archived')),
    created_at        DATETIME NOT NULL DEFAULT (datetime('now')),
    updated_at        DATETIME NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_books_legacy_id  ON books (legacy_id);
CREATE INDEX IF NOT EXISTS idx_books_category   ON books (category_prefix);
CREATE INDEX IF NOT EXISTS idx_books_status     ON books (status);
CREATE INDEX IF NOT EXISTS idx_books_year       ON books (publish_year);
CREATE INDEX IF NOT EXISTS idx_books_location   ON books (location_code);

-- Automatikus updated_at karbantartás
CREATE TRIGGER IF NOT EXISTS trg_books_updated_at
AFTER UPDATE ON books
FOR EACH ROW
WHEN new.updated_at = old.updated_at
BEGIN
    UPDATE books SET updated_at = datetime('now') WHERE id = new.id;
END;

------------------------------------------------------------------------------
-- 3. Olvasók (tagok)
------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS members (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    card_number  TEXT NOT NULL UNIQUE,
    full_name    TEXT NOT NULL,
    email        TEXT,
    phone        TEXT,
    address      TEXT,
    notes        TEXT,
    is_active    INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at   DATETIME NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_members_name ON members (full_name);
CREATE INDEX IF NOT EXISTS idx_members_active ON members (is_active);

------------------------------------------------------------------------------
-- 4. Kölcsönzések
------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS loans (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id           INTEGER NOT NULL REFERENCES books (id) ON DELETE CASCADE,
    member_id         INTEGER NOT NULL REFERENCES members (id) ON DELETE RESTRICT,
    borrowed_at       DATETIME NOT NULL DEFAULT (datetime('now')),
    due_date          DATETIME NOT NULL,
    returned_at       DATETIME,
    extensions_count  INTEGER NOT NULL DEFAULT 0,
    notes             TEXT
);

CREATE INDEX IF NOT EXISTS idx_loans_book      ON loans (book_id);
CREATE INDEX IF NOT EXISTS idx_loans_member    ON loans (member_id);
CREATE INDEX IF NOT EXISTS idx_loans_due       ON loans (due_date);
CREATE INDEX IF NOT EXISTS idx_loans_returned  ON loans (returned_at);

------------------------------------------------------------------------------
-- 5. Beállítások (kulcs-érték)
------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS settings (
    key    TEXT PRIMARY KEY NOT NULL,
    value  TEXT NOT NULL
);

------------------------------------------------------------------------------
-- 6. Teljes szöveges keresés (FTS5, cirill + ékezetes kereséshez)
------------------------------------------------------------------------------
CREATE VIRTUAL TABLE IF NOT EXISTS books_fts USING fts5 (
    title,
    author,
    isbn,
    location_code,
    publisher,
    note,
    content = 'books',
    content_rowid = 'id',
    tokenize = "unicode61 remove_diacritics 2"
);

CREATE TRIGGER IF NOT EXISTS trg_books_fts_insert
AFTER INSERT ON books
BEGIN
    INSERT INTO books_fts (rowid, title, author, isbn, location_code, publisher, note)
    VALUES (new.id, new.title, new.author, new.isbn, new.location_code, new.publisher, new.note);
END;

CREATE TRIGGER IF NOT EXISTS trg_books_fts_delete
AFTER DELETE ON books
BEGIN
    INSERT INTO books_fts (books_fts, rowid, title, author, isbn, location_code, publisher, note)
    VALUES ('delete', old.id, old.title, old.author, old.isbn, old.location_code, old.publisher, old.note);
END;

CREATE TRIGGER IF NOT EXISTS trg_books_fts_update
AFTER UPDATE ON books
BEGIN
    INSERT INTO books_fts (books_fts, rowid, title, author, isbn, location_code, publisher, note)
    VALUES ('delete', old.id, old.title, old.author, old.isbn, old.location_code, old.publisher, old.note);
    INSERT INTO books_fts (rowid, title, author, isbn, location_code, publisher, note)
    VALUES (new.id, new.title, new.author, new.isbn, new.location_code, new.publisher, new.note);
END;

------------------------------------------------------------------------------
-- 7. Alapadatok: 22 kategória-előtag három nyelven
------------------------------------------------------------------------------
INSERT OR IGNORE INTO categories (prefix, name_uk, name_hu, name_en, sort_order) VALUES
    ('Лі',  'Художня література',        'Szépirodalom',            'Fiction / Literature',        1),
    ('Іс',  'Історична література',      'Történelem',              'History',                     2),
    ('По',  'Поезія',                    'Költészet',               'Poetry',                      3),
    ('Каз', 'Казки',                     'Mesék',                   'Fairy tales',                 4),
    ('Інш', 'Іншомовні видання',         'Idegen nyelvű kiadványok','Foreign-language editions',   5),
    ('Під', 'Підручники та посібники',   'Tankönyvek',              'Textbooks',                   6),
    ('Тур', 'Туризм і краєзнавство',     'Turizmus és honismeret',  'Tourism & local history',     7),
    ('Імя', 'Видатні імена та біографії','Életrajzok',              'Biographies',                 8),
    ('Укр', 'Українознавство',           'Ukrajinisztika',          'Ukrainian studies',           9),
    ('Рел', 'Релігія',                   'Vallás',                  'Religion',                   10),
    ('Діа', 'Діаспора',                  'Diaszpóra',               'Diaspora',                   11),
    ('Пол', 'Політика',                  'Politika',                'Politics',                   12),
    ('Нар', 'Народознавство',            'Néprajz',                 'Folklore & ethnography',     13),
    ('Чит', 'Позакласне читання',        'Olvasókönyvek',           'Graded readers',             14),
    ('Сло', 'Словники',                  'Szótárak',                'Dictionaries',               15),
    ('Мист','Мистецтво',                 'Művészet',                'Art',                        16),
    ('Енц', 'Енциклопедії',              'Enciklopédiák',           'Encyclopedias',              17),
    ('Пуб', 'Публіцистика',              'Publicisztika',           'Journalism & essays',        18),
    ('Вір', 'Вірші',                     'Versek',                  'Poems',                      19),
    ('Дов', 'Довідкова література',      'Kézikönyvek',             'Reference works',            20),
    ('Бук', 'Букварі та абетки',         'Ábécéskönyvek',           'Primers & alphabets',        21),
    ('Інд', 'Індивідуальний фонд',       'Egyedi kiadványok',       'Individual holdings',        22);

------------------------------------------------------------------------------
-- 8. Alapbeállítások
------------------------------------------------------------------------------
INSERT OR IGNORE INTO settings (key, value) VALUES
    ('loan_period_days',    '30'),
    ('max_loans_per_member','5'),
    ('extension_days',      '14'),
    ('default_language',    'hu'),
    ('library_name',        'Бібліотека «Прометей» / Prometheus Könyvtár'),
    ('currency',            'HUF'),
    ('due_soon_days',       '3');
