Készíts egy teljes értékű, éles használatra alkalmas könyvtárkezelő alkalmazást Rust nyelven. Ne használj helykitöltő (`todo!()`, `unimplemented!()`) kódokat, a projekt legyen lefordítható és azonnal futtatható.

### 1. Technológiai stack és architektúra
- **Backend:** Rust (`axum`, `tokio`, `serde`, `serde_json`, `csv`, `chrono`, `uuid`).
- **Adatbázis:** SQLite (`sqlx` crate használatával, beágyazott SQL migrációkkal). A kapcsolat indításkor automatikusan hozza létre az adatbázist és futtassa le a migrációkat. Teljes UTF-8 és SQLite FTS5 támogatás (cirill és magyar ékezetes karakterekre is működő kereséssel).
- **Frontend:** A Rust binárisba beágyazott (`rust-embed` vagy `include_str!`), modern, reszponzív, egyoldalas vagy HTMX/vanilla JS alapú webes felhasználói felület, amely az alkalmazás indításakor automatikusan elérhető a `http://127.0.0.1:3000` címen (és induláskor opcionálisan megnyitja a böngészőt).
- **Többnyelvűség (i18n):** A teljes felhasználói felület támogassa a **magyar (`hu`)**, az **ukrán (`uk`)** és az **angol (`en`)** nyelvet. Legyen gyors nyelvváltó a fejlécben (a választott nyelvet tárolja el a böngésző `localStorage`-ban és/vagy az adatbázis beállításaiban). Minden menüpont, gomb, űrlap, státusz, kategória, hibaüzenet és export/nyomtatási sablon legyen lefordítva mindhárom nyelvre.

### 2. Adatbázis-séma (SQLite)
Tervezd meg a következő táblákat:
1. `categories`:
   - `prefix` (PRIMARY KEY, pl. `Лі`, `Іс`, `По`, `Рел`, `Діа`, `Сло`, `Дов`, `Інд`, `Нар`, `Імя`, `Під`, `Тур`, `Інш`, `Бук`, `Чит`, `Вір`, `Енц`, `Укр`, `Каз`, `Мист`, `Пуб`, `Пол`)
   - `name_uk`, `name_hu`, `name_en` (háromnyelvű megnevezések, pl. Література / Irodalom / Literature)
2. `books`:
   - `id` (INTEGER PRIMARY KEY AUTOINCREMENT)
   - `legacy_id` (INTEGER, nullable – a CSV `booksID` mezője)
   - `title` (TEXT NOT NULL)
   - `author` (TEXT – a CSV `writer` mezője)
   - `publisher` (TEXT – a CSV `press` mezője)
   - `publish_year` (TEXT / INTEGER – tisztított évszám, szükség esetén eredeti szöveggel)
   - `page_count` (INTEGER, nullable)
   - `illustrator` (TEXT – a CSV `illust` mezője)
   - `isbn` (TEXT)
   - `note` (TEXT)
   - `location_code` (TEXT – a CSV `loc` mezője, pl. `Лі 147`)
   - `category_prefix` (TEXT – a `loc`-ból kinyert előtag, pl. `Лі`)
   - `status` (TEXT NOT NULL – `available`, `borrowed`, `damaged`, `lost`, `archived`)
   - `created_at`, `updated_at` (DATETIME)
3. `members` (Olvasók):
   - `id`, `card_number` (egyedi olvasójegy szám), `full_name`, `email`, `phone`, `address`, `notes`, `is_active`, `created_at`
4. `loans` (Kölcsönzések):
   - `id`, `book_id` (FK -> books), `member_id` (FK -> members), `borrowed_at`, `due_date`, `returned_at` (nullable), `extensions_count` (INTEGER), `notes`
5. `settings`:
   - `key`, `value` (pl. alapértelmezett kölcsönzési napok száma: 30, max kölcsönözhető könyvek száma olvasónként: 5, alapértelmezett nyelv).

### 3. Meglévő CSV import és export funkció (Kritikus követelmény!)
A jelenlegi könyvállomány CSV formátumban áll rendelkezésre az alábbi fejléccel:
`"booksID","title","press","publishdate","pegecount","illust","isbn","note","writer","out","da","loc","stat"`

Készíts egy robusztus CSV importáló modult (elérhető a webes felületről fájlfeltöltéssel és opcionálisan CLI argumentummal is), amely kezeli az alábbi valós adatproblémákat:
- A `pegecount` elírt oszlopnevet kezelje oldalszámként.
- Kezelje a több sorba tördelt, idézőjelek közötti mezőket (`csv` crate).
- Hagyja ki a teljesen üres sorokat (ahol `title` és `loc` is üres).
- Tisztítsa meg a mezőket a felesleges whitespace-ektől, felesleges dupla idézőjelektől (`""`), valamint az `ISBN `, `ISNB `, `IBSN ` prefixektől és a pusztán `"-"` értékektől.
- A `publishdate` mezőből intelligensen próbálja kinyerni az évszámot (pl. `"2006.-"` -> `2006`, `"» 2006"` -> `2006`, `"1994-2005"` megtartása).
- A `loc` mezőből bontsa ki a kategória előtagot (pl. `"Лі 147"` -> `Лі`) és kapcsolja a `categories` táblához. Ha új előtag szerepel, automatikusan vegye fel.
- A `stat` / `out` mezők alapján állítsa be a státuszt (`available` vagy `borrowed`).
- **Import előnézet (Dry-run) és Riport:** Feltöltés után mutassa meg az import összefoglalóját (beolvasott sorok, új könyvek, kihagyott üres sorok, duplikátumok/ütközések kezelési módja: kihagyás vagy felülírás `legacy_id`/`loc` alapján, valamint a hibás/furcsa sorok listája).
- **Export:** Lehessen exportálni a teljes könyvkatalógust, a szűrt találatokat és a kölcsönzési listát UTF-8 (BOM-os, Excel-barát) CSV formátumba.

### 4. Könyvtári funkciók (teljes funkcionalitás)
1. **Irányítópult (Dashboard):**
   - Összes könyv, elérhető könyvek, jelenleg kölcsönzött könyvek, lejárt határidejű kölcsönzések száma, regisztrált olvasók száma.
   - Kategória szerinti megoszlás grafikonon/táblázatban.
   - Figyelmeztetések listája a lejárt vagy hamarosan lejáró kölcsönzésekről.
2. **Katalóguskezelés (Könyvek):**
   - Gyorskereső (cím, szerző, ISBN, polckód/jelzet, kiadó, megjegyzés alapján – kis- és nagybetű-független cirill és latin keresés!).
   - Részletes szűrés: kategória (`loc` előtag), státusz, kiadási év tartomány, lapozás és rendezés minden oszlopra.
   - Új könyv felvétele: kategória kiválasztásakor automatikusan ajánlja fel a következő szabad `location_code`-ot (pl. ha az utolsó `Лі 840`, javasolja a `Лі 841`-et).
   - Könyv szerkesztése, duplikálása (új példány gyors felvétele), státusz módosítása (selejtezés, sérült, elveszett).
   - Nyomtatható könyvcímke / QR-kód vagy vonalkód nézet a polckódhoz (`loc`).
3. **Kölcsönzés és Visszavétel (Circulation):**
   - Gyors kiadás: olvasó keresése (név vagy olvasójegy alapján) + könyv keresése (polckód, ISBN vagy cím alapján), majd 1 kattintásos kölcsönzés (figyelve a max. példánylimitre és az olvasó aktív státuszára).
   - Gyors visszavétel és határidő-hosszabbítás (+14 / +30 nap).
   - Aktív és lejárt kölcsönzések külön füleken, késedelmi napok számolásával.
4. **Olvasók (Tagok) kezelése:**
   - Új olvasó felvétele (automatikus olvasójegy-szám generálással), szerkesztés, deaktiválás.
   - Olvasó adatlapja: aktuálisan nála lévő könyvek és teljes korábbi kölcsönzési előzmények.
5. **Leltár, Riportok és Karbantartás:**
   - Nyomtatható leltárív kategóriánként vagy polckód-tartományonként.
   - Top kölcsönzött könyvek és legaktívabb olvasók statisztikája.
   - Adatbázis biztonsági mentés (SQLite fájl letöltése a böngészőből) és rendszerbeállítások módosítása.

### 5. Kódminőség és átadás
- Készíts tiszta, moduláris projektstruktúrát (`src/db/`, `src/models/`, `src/handlers/`, `src/services/csv_import.rs`, `src/i18n/`, `migrations/`, `static/`).
- Írj unit teszteket legalább a CSV-tisztító és parszoló logikára (a hibás/többsoros/hiányos mezők tesztelésével) és a kölcsönzési szabályokra.
- Adj rövid `README.md`-t ukrán, magyar és angol nyelvű indítási útmutatóval (`cargo run --release`).

Először mutasd be a projekt könyvtárszerkezetét és a `Cargo.toml` fájlt, majd lépésről lépésre írd meg a teljes kódot hiánytalanul!

Hasznos tippek a prompt használatához:

    A CSV fájlt is töltsd fel a prompt mellé, amikor elindítod a kódkészítést (különösen, ha olyan AI-t használsz, mint a Claude Code, Cursor vagy ChatGPT), így az AI közvetlenül le is tudja tesztelni az importáló modult a valós adataidon.

    Ha egyetlen lépésben sok lenne a kód: Ha a választott AI válaszhossza korlátozott (pl. webes chat felületen), nyugodtan írd hozzá a prompt végére: "Mivel a kód terjedelmes, modulonként haladjunk, és minden blokk végén várd meg a 'Folytasd' utasításomat, de semmit ne hagyj ki!" – ha viszont Cursor, Windsurf vagy Claude Code ügynökben futtatod, az magától létrehozza az összes fájlt és le is fordítja (cargo check / cargo test).

    Miért Web UI + Axum + SQLite? Rustban az egui is jó opció, de a böngészős felület (egybe fordítva a Rust szerverrel, külső adatbázis-szerver telepítése nélkül) sokkal szebben kezeli a háromnyelvű (cirill + ékezetes) tipográfiát, a nyomtatható leltáríveket, és akár helyi hálózaton több gépről is megnyitható a könyvtárban, miközben ugyanúgy egyetlen futtatható program marad.