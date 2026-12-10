-- Prometheus Library – 3. migráció: foglalások / várólista
--
-- KIZÁRÓLAG ÚJ OBJEKTUMOKAT hoz létre. A meglévő táblák (books, members, loans,
-- categories, settings) szerkezete és adatai nem változnak, ezért a migráció a
-- már használatban lévő adatbázison is veszteség nélkül lefut.
--
-- Életciklus (status):
--   waiting   – sorban áll, a könyv még ki van kölcsönözve
--   ready     – a könyv visszajött, félre van téve; `hold_until`-ig átvehető
--   fulfilled – az olvasó átvette (kölcsönzés rögzítve)
--   cancelled – lemondták / törölték
--   expired   – a félretartás ideje lejárt, nem vették át
--
-- A `book_id`/`member_id` törlése kaszkádolt: törölt könyv vagy olvasó nyitott
-- előjegyzései értelmüket vesztik. (A kölcsönzési előzménnyel rendelkező könyv
-- amúgy sem törölhető.)

CREATE TABLE IF NOT EXISTS reservations (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id     INTEGER NOT NULL REFERENCES books(id)   ON DELETE CASCADE,
    member_id   INTEGER NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    status      TEXT    NOT NULL DEFAULT 'waiting'
                CHECK (status IN ('waiting', 'ready', 'fulfilled', 'cancelled', 'expired')),
    created_at  DATETIME NOT NULL,
    notified_at DATETIME,
    hold_until  DATE,
    closed_at   DATETIME,
    notes       TEXT
);

-- Egy olvasó egy könyvre egyszerre csak egy nyitott előjegyzést tarthat.
CREATE UNIQUE INDEX IF NOT EXISTS idx_reservations_one_open_per_member_book
    ON reservations (book_id, member_id)
    WHERE status IN ('waiting', 'ready');

-- Egy példányt egyszerre legfeljebb egy olvasónak lehet félretenni.
CREATE UNIQUE INDEX IF NOT EXISTS idx_reservations_one_ready_per_book
    ON reservations (book_id)
    WHERE status = 'ready';

CREATE INDEX IF NOT EXISTS idx_reservations_queue
    ON reservations (book_id, status, id);

CREATE INDEX IF NOT EXISTS idx_reservations_member
    ON reservations (member_id, status);
