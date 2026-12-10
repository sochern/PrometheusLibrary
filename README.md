# Prometheus Könyvtár / Бібліотека «Прометей» / Prometheus Library

Többnyelvű (**magyar / українська / English**) könyvtárkezelő rendszer Rust nyelven.
Egyetlen futtatható fájl: beágyazott SQLite adatbázis, beágyazott webes felület,
robusztus CSV import a meglévő könyvállományhoz.

---

## 🇭🇺 Magyar – indítás

### Követelmények
- Rust 1.89+ (`rustup`), Windows/Linux/macOS
- Nincs szükség külső adatbázis-szerverre

### Indítás

```bash
cargo run --release
```

Ezután a felület automatikusan megnyílik a böngészőben:
**http://127.0.0.1:3000**

Induláskor az adatbázis (`data/library.sqlite`) és a migrációk automatikusan
létrejönnek, a 22 kategória-előtag háromnyelvű nevével együtt.

### Meglévő CSV importálása

```bash
# 1) Előnézet (dry-run) – semmi nem íródik az adatbázisba
cargo run --release -- --import sample_data/dbo.booksukr.csv --dry-run

# 2) Éles import
cargo run --release -- --import sample_data/dbo.booksukr.csv
```

Vagy a felületen: **Import / Export** fül → *Fájl kiválasztása* →
*Előnézet* / *Importálás indítása*.

> **Megjegyzés:** egyetlen mező sem kötelező. A hiányos sorok (üres cím,
> szerző, ISBN, jelzet stb.) is importálódnak; csak azok a sorok maradnak ki,
> amelyekben a `booksID`-n kívül semmilyen adat nincs. A hiányzó cím
> figyelmeztetésként (`warn_missing_title`) jelenik meg a riportban.

### Parancssori kapcsolók

| Kapcsoló | Jelentés |
|---|---|
| `--db <útvonal>` | SQLite adatbázisfájl (alapérték: `data/library.sqlite`) |
| `--import <csv>` | CSV importálása indításkor |
| `--dry-run` | Import előnézet írás nélkül |
| `--drop-db` | Az adatbázis eldobása: minden tábla törlése, majd a séma újraépítése |
| `-p`, `--port <port>` | Port (alapérték: `3000`) |
| `--no-open` | Ne nyissa meg a böngészőt |
| `--no-tray` | Ne hozzon létre tálcaikont (Windows) |
| `--force` | Egypéldányos védelem kihagyása (több példány indítása) |
| `-V`, `--version` | Verzió kiírása |
| `-h`, `--help` | Súgó |

A `--drop-db` (röviden `--drop`, `--reset`) minden táblát, nézetet és triggert
eldob, majd újra lefuttatja a migrációkat, így üres, de használható adatbázist
kap (a 22 kategória-előtag és a beállítások újra létrejönnek). Ha nincs mellette
`--import`, a program a kiürítés után kilép. Az adatbázisfájl maga megmarad.

```bash
# Teljes kiürítés, majd kilépés
cargo run --release -- --drop-db

# Kiürítés és azonnali újraimportálás
cargo run --release -- --drop-db --import sample_data/dbo.booksukr.csv
```

### Tálcaikon (Windows)

Indítás után az alkalmazás megjelenik a rendszerterületen (az óra mellett):

| Művelet | Eredmény |
|---|---|
| **Jobb egérgomb** | Menü: *Megnyitás böngészőben*, *Beállítások…*, *Névjegy*, *Kilépés* |
| **Dupla bal egérgomb** | Megnyitja az alkalmazást a böngészőben |

A **Kilépés** menüpont teljesen leállítja a szervert és bezárja a programot.
Ha a tálca nem elérhető, használja a `--no-tray` kapcsolót, és a `Ctrl+C`-vel lépjen ki.

### Konzolablak (Windows)

A kiadási `prometheus-library.exe` **ablakos (GUI) alrendszerű**, ezért dupla
kattintásra **nem nyílik konzolablak** – az alkalmazás csendben elindul, és
megnyitja a böngészőt. A parancssori üzemmód továbbra is elérhető: ha az
`exe`-t **terminálból** indítja (pl. `prometheus-library.exe --help`), a
kimenet a terminálban jelenik meg, és az átirányítás (`> fájl`, csővezeték) is
működik. Fejlesztéskor (`cargo run`) a konzol megmarad a naplókhoz.

### Egypéldányos védelem

A program induláskor zárat kér az adatbázis melletti `<adatbázis>.lock` fájlra.
Ha már fut egy példány, a második **nem indul el**, hanem háromnyelvű üzenetet
ír ki (ablakos módban üzenetablakban, terminálból indítva a hibacsatornán), és
`1`-es kilépési kóddal tér vissza. A zár a folyamat kilépésekor automatikusan
felszabadul, ezért összeomlás után sem marad „árva” zár.

```bash
# Szándékos második példány (pl. másik porton, teszteléshez)
prometheus-library.exe --force --port 3100
```

### Tesztek

```bash
cargo test
```

A tesztek lefedik a CSV-tisztítást (elírt `pegecount`, többsoros mezők, üres
sorok, piszkos évszámok/ISBN-ek, Windows-1251 visszaesés), a kölcsönzési
szabályokat és az export BOM-kezelését.

---

## 🇺🇦 Українська – запуск

### Вимоги
- Rust 1.89+ (`rustup`), Windows/Linux/macOS
- Зовнішній сервер бази даних не потрібен

### Запуск

```bash
cargo run --release
```

Веб-інтерфейс відкриється автоматично: **http://127.0.0.1:3000**

База даних (`data/library.sqlite`) та міграції створюються автоматично разом
із 22 префіксами категорій трьома мовами.

### Імпорт наявного CSV

```bash
# 1) Перегляд (dry-run) – нічого не записується в базу
cargo run --release -- --import sample_data/dbo.booksukr.csv --dry-run

# 2) Повний імпорт
cargo run --release -- --import sample_data/dbo.booksukr.csv
```

Або через інтерфейс: вкладка **Імпорт / Експорт** → *Обрати файл* →
*Перегляд* / *Почати імпорт*.

### Параметри командного рядка

| Параметр | Значення |
|---|---|
| `--db <шлях>` | Файл бази SQLite (типово: `data/library.sqlite`) |
| `--import <csv>` | Імпорт CSV при запуску |
| `--dry-run` | Перегляд імпорту без запису |
| `--drop-db` | Видалення бази: усі таблиці, потім повторне створення схеми |
| `-p`, `--port <порт>` | Порт (типово: `3000`) |
| `--no-open` | Не відкривати браузер |
| `--no-tray` | Не створювати значок у лотку (Windows) |
| `--force` | Обійти захист від кількох примірників (запустити ще один) |
| `-V`, `--version` | Вивести версію |
| `-h`, `--help` | Довідка |

`--drop-db` (скорочено `--drop`, `--reset`) видаляє всі таблиці, подання та
тригери, після чого повторно виконує міграції — база залишається порожньою, але
готовою до роботи (22 префікси категорій і налаштування створюються заново).
Якщо не вказано `--import`, програма завершується після очищення. Сам файл бази
залишається на місці.

```bash
# Повне очищення та вихід
cargo run --release -- --drop-db

# Очищення й одразу повторний імпорт
cargo run --release -- --drop-db --import sample_data/dbo.booksukr.csv
```

### Значок у системному лотку (Windows)

Після запуску програма з'являється у системному лотку (біля годинника):

| Дія | Результат |
|---|---|
| **Правий клік** | Меню: *Відкрити у браузері*, *Налаштування…*, *Про програму*, *Вихід* |
| **Подвійний лівий клік** | Відкриває застосунок у браузері |

Пункт **Вихід** повністю зупиняє сервер і закриває програму.
Якщо лоток недоступний, використовуйте `--no-tray` і завершуйте через `Ctrl+C`.

### Консольне вікно (Windows)

Релізний `prometheus-library.exe` зібрано як **GUI-застосунок**, тому подвійний
клік **не відкриває консольного вікна** – програма тихо запускається й
відкриває браузер. Режим командного рядка залишається доступним: якщо
запустити `exe` **з термінала** (напр. `prometheus-library.exe --help`),
вивід з'явиться в терміналі, і перенаправлення (`> файл`, конвеєр) також
працює. Під час розробки (`cargo run`) консоль зберігається для логів.

### Захист від кількох примірників

Під час запуску програма бере блокування на файл `<база>.lock` поряд із базою
даних. Якщо один примірник уже працює, другий **не запускається**, а показує
повідомлення трьома мовами (у GUI-режимі — у вікні повідомлення, з термінала —
у stderr) і завершується з кодом `1`. Блокування звільняється автоматично після
завершення процесу, тому після збою «осиротілого» блокування не залишається.

```bash
# Навмисний другий примірник (напр. на іншому порту, для тестування)
prometheus-library.exe --force --port 3100
```

### Тести

```bash
cargo test
```

Тести покривають очищення CSV (помилковий стовпець `pegecount`, багаторядкові
поля, порожні рядки, «брудні» роки/ISBN, резервне декодування Windows-1251),
правила видачі та коректність BOM у експорті.

---

## 🇬🇧 English – getting started

### Requirements
- Rust 1.89+ (`rustup`), Windows/Linux/macOS
- No external database server required

### Run

```bash
cargo run --release
```

The UI opens automatically in your browser: **http://127.0.0.1:3000**

On startup the database (`data/library.sqlite`) and migrations are created
automatically, including all 22 category prefixes with three-language names.

### Importing the existing CSV

```bash
# 1) Preview (dry-run) – nothing is written to the database
cargo run --release -- --import sample_data/dbo.booksukr.csv --dry-run

# 2) Real import
cargo run --release -- --import sample_data/dbo.booksukr.csv
```

Or from the UI: **Import / Export** tab → *Choose file* →
*Preview* / *Start import*.

> **Note:** no field is required. Rows with missing data (empty title, author,
> ISBN, location, etc.) are imported as well; only rows that contain nothing
> but the `booksID` are skipped. A missing title is reported as a warning
> (`warn_missing_title`).

### Command-line options

| Option | Meaning |
|---|---|
| `--db <path>` | SQLite database file (default: `data/library.sqlite`) |
| `--import <csv>` | Import a CSV at startup |
| `--dry-run` | Import preview without writes |
| `--drop-db` | Drop the database: remove every table, then rebuild the schema |
| `-p`, `--port <port>` | Port (default: `3000`) |
| `--no-open` | Do not open the browser |
| `--no-tray` | Do not create a tray icon (Windows) |
| `--force` | Skip the single-instance guard (start another instance) |
| `-V`, `--version` | Print the version |
| `-h`, `--help` | Help |

`--drop-db` (aliases `--drop`, `--reset`) drops every table, view and trigger,
then re-runs the migrations, leaving an empty but usable database (the 22
category prefixes and the settings are recreated). Without `--import` the
program exits after clearing. The database file itself is kept.

```bash
# Clear everything and exit
cargo run --release -- --drop-db

# Clear and immediately re-import
cargo run --release -- --drop-db --import sample_data/dbo.booksukr.csv
```

### System tray icon (Windows)

After launch the app appears in the notification area (next to the clock):

| Action | Result |
|---|---|
| **Right click** | Menu: *Open in browser*, *Settings…*, *About*, *Quit* |
| **Double left click** | Opens the app in the browser |

**Quit** stops the server completely and closes the program.
If the tray is unavailable, use `--no-tray` and exit with `Ctrl+C`.

### Console window (Windows)

The release `prometheus-library.exe` is built as a **GUI application**, so
double-clicking it **does not open a console window** – the app starts silently
and opens the browser. Command-line mode is still available: if you launch the
`exe` **from a terminal** (e.g. `prometheus-library.exe --help`), the output
appears in the terminal, and redirection (`> file`, pipes) works too. During
development (`cargo run`) the console is kept for logs.

### Single-instance guard

On startup the program takes a lock on a `<database>.lock` file next to the
database. If an instance is already running, the second one **does not start**;
it shows a message in all three languages (a message box in GUI mode, stderr
when launched from a terminal) and exits with code `1`. The lock is released
automatically when the process exits, so a crash never leaves a stale lock
behind.

```bash
# Deliberate second instance (e.g. on another port, for testing)
prometheus-library.exe --force --port 3100
```

### Tests

```bash
cargo test
```

Tests cover CSV cleaning (misspelled `pegecount`, multiline fields, blank rows,
dirty years/ISBNs, Windows-1251 fallback), the lending rules, and export BOM
handling.

---

## Kiadások / Релізи / Releases

**🇭🇺 Magyar** – A kész, futtatható Windows-verzió a GitHub **Releases** oldalon
érhető el (`prometheus-library-vX.Y.Z-windows-x64.zip` + `.sha256`
ellenőrzőösszeg). A bináris statikus C runtime-nal készül, ezért **nem igényel
külön telepítést**: kicsomagolás után a `prometheus-library.exe` azonnal
futtatható.

**🇺🇦 Українська** – Готова робоча версія для Windows доступна на сторінці
**Releases** (`prometheus-library-vX.Y.Z-windows-x64.zip` + контрольна сума
`.sha256`). Бінарний файл зібрано зі статичним C runtime, тому **не потребує
окремого встановлення**: після розпакування `prometheus-library.exe` одразу
готовий до запуску.

**🇬🇧 English** – The ready-to-run Windows build is published on the GitHub
**Releases** page (`prometheus-library-vX.Y.Z-windows-x64.zip` + `.sha256`
checksum). The binary is built with a static C runtime, so it **needs no
separate installation**: unzip and run `prometheus-library.exe`.

Új kiadás készítése / Створення нового релізу / Creating a new release
(a `.github/workflows/release.yml` automatikusan lefut):

```bash
# 1) verzió emelése a Cargo.toml-ban (pl. 0.1.0 -> 0.2.0)
# 2) commit és push
git add Cargo.toml Cargo.lock
git commit -m "Release v0.2.0"
git push
# 3) tag és push -> a CI buildel és közzéteszi a Release-t
git tag -a v0.2.0 -m "Prometheus Library v0.2.0"
git push origin v0.2.0
```

A `.github/workflows/ci.yml` minden push és pull request esetén lefuttatja a
`cargo fmt --check`, `cargo clippy -D warnings` és `cargo test` ellenőrzéseket
Windows és Linux alatt.

### Kódaláírás / Підпис коду / Code signing

**🇭🇺 Magyar** – Az aláírás nélküli, frissen fordított binárisokat a Windows
SmartScreen („A Windows megvédte a számítógépét”) és néha a Defender is
megjelölheti. Ez **nem vírus**, hanem reputációhiány: a Windows nem ismeri a
kiadót. A megoldás a bináris **kódaláírása** egy megbízható tanúsítvánnyal.

Ez a projekt nyílt forráskódú (MIT) és nyilvános, ezért jogosult lehet a
[**SignPath Foundation**](https://signpath.org/) ingyenes aláírására. A
folyamat:

1. Jelentkezés a SignPath Foundation-nél (nyilvános repó + OSI-licenc kell).
2. A SignPath ad egy *organization ID*-t, *project*, *signing policy* és
   *artifact configuration* slugot, valamint egy API tokent.
3. A GitHub repóban (Settings → Secrets and variables → Actions):
   - **Variables**: `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`,
     `SIGNPATH_SIGNING_POLICY_SLUG`, `SIGNPATH_ARTIFACT_CONFIGURATION_SLUG`
   - **Secrets**: `SIGNPATH_API_TOKEN`
4. Amint a `SIGNPATH_ORGANIZATION_ID` változó be van állítva, a
   `release.yml` automatikusan aláírja a binárist a kiadás előtt. Amíg nincs
   beállítva, a lépések kimaradnak, és a kiadás aláíratlanul készül el.

Alternatívák: **Azure Trusted Signing** (olcsó, de igazolt szervezeti/egyéni
identitást és legalább 3 éves igazolható előzményt kér), kereskedelmi
**OV/EV tanúsítvány** (drága, identitás-ellenőrzéssel jár). Az **önmagának
kiállított tanúsítvány nem segít** – a SmartScreen nem fogadja el.

Aláírás nélkül is javítja a helyzetet, ha a binárison van ikon és
verzióinformáció (ezt a `build.rs` automatikusan beágyazza), valamint ha a
felhasználók a Defender
[false-positive bejelentő oldalán](https://www.microsoft.com/en-us/wdsi/filesubmission)
jelzik a téves riasztást.

**🇺🇦 Українська** – Свіжозібрані непідписані бінарні файли Windows SmartScreen
(«Windows захистив ваш комп'ютер») і іноді Defender можуть позначити як
підозрілі. Це **не вірус**, а брак репутації: Windows не знає видавця.
Рішення — **підпис коду** надійним сертифікатом.

Проєкт має відкритий код (MIT) і публічний репозиторій, тому може мати право
на безкоштовний підпис від [**SignPath Foundation**](https://signpath.org/).
Порядок: подати заявку → отримати *organization ID*, *project*,
*signing policy*, *artifact configuration* slug та API-токен → додати їх у
GitHub (Settings → Secrets and variables → Actions) як змінні
`SIGNPATH_*` і секрет `SIGNPATH_API_TOKEN`. Щойно змінну
`SIGNPATH_ORGANIZATION_ID` встановлено, `release.yml` автоматично підпише
бінарний файл перед публікацією; інакше кроки пропускаються.

Альтернативи: **Azure Trusted Signing** (дешево, але потрібна підтверджена
ідентичність і щонайменше 3 роки історії), комерційний **OV/EV сертифікат**
(дорого). **Самопідписаний сертифікат не допомагає** — SmartScreen його не
приймає. Навіть без підпису ситуацію покращує наявність іконки та
версійної інформації у файлі (це робить `build.rs`).

**🇬🇧 English** – Freshly built, unsigned binaries are often flagged by Windows
SmartScreen ("Windows protected your PC") and sometimes by Defender. This is
**not a virus** but a lack of reputation: Windows does not know the publisher.
The fix is **code signing** with a trusted certificate.

This project is open source (MIT) and public, so it may qualify for free
signing from the [**SignPath Foundation**](https://signpath.org/). The flow:
apply → receive an *organization ID*, *project*, *signing policy* and
*artifact configuration* slug plus an API token → add them to GitHub
(Settings → Secrets and variables → Actions) as the `SIGNPATH_*` variables and
the `SIGNPATH_API_TOKEN` secret. Once `SIGNPATH_ORGANIZATION_ID` is set,
`release.yml` signs the binary automatically before publishing; otherwise the
steps are skipped and the release is produced unsigned.

Alternatives: **Azure Trusted Signing** (cheap, but requires a verified
organization/individual identity and at least 3 years of verifiable history),
a commercial **OV/EV certificate** (expensive). A **self-signed certificate
does not help** – SmartScreen rejects it. Even without signing, having an icon
and version information embedded in the binary (done automatically by
`build.rs`) improves the situation, as does reporting the false positive via
Microsoft's
[submission page](https://www.microsoft.com/en-us/wdsi/filesubmission).

---

## Projektstruktúra / Структура / Project layout

```
PrometheusLibrary/
├── Cargo.toml
├── Cargo.lock
├── build.rs                         # Windows ikon + verzióinformáció beágyazása
├── rust-toolchain.toml              # rögzített Rust verzió (helyi + CI)
├── LICENSE                          # MIT licenc
├── README.md
├── SPEC.md
├── .github/
│   └── workflows/
│       ├── ci.yml                   # fmt + clippy + teszt (Windows és Linux)
│       └── release.yml              # v* tag -> Windows ZIP + SHA256 + Release
├── migrations/
│   ├── 20240101000000_init.sql      # séma + FTS5 + 22 kategória (3 nyelven)
│   ├── 20240102000000_members_fts_and_loan_guard.sql  # olvasókeresés (FTS5), egy aktív kölcsönzés/példány
│   └── 20240103000000_reservations.sql  # foglalások / várólista (új tábla)
├── static/                          # beágyazott webes felület (rust-embed)
│   ├── index.html                   # oldalváz: oldalsáv, felső sáv, párbeszédpanelek
│   ├── app.css                      # világos/sötét téma, reszponzív, nyomtatási nézet
│   ├── core.js                      # közös mag: fordítás, API, ikonok, párbeszédek
│   ├── labels.js                    # Code 128 vonalkód + címkenyomtatás
│   ├── views.js                     # irányítópult, katalógus, könyvpanel/-űrlap
│   ├── views2.js                    # kölcsönzés, olvasók, riportok, import, beállítások
│   └── boot.js                      # indulás, hash-útválasztás, billentyűparancsok
├── sample_data/
│   └── dbo.booksukr.csv             # valós, zajos forrás (4243 sor)
└── src/
    ├── main.rs                      # CLI: --db/--import/--port/--no-open/--no-tray/--dry-run/--drop-db/--force/--version
    ├── lib.rs                       # AppState + Router
    ├── error.rs                     # AppError → háromnyelvű JSON hibaválasz
    ├── single_instance.rs           # egypéldányos védelem (zárfájl)
    ├── tray/                        # (Windows) rendszerterületi tálcaikon
    │   ├── mod.rs                   # menü, üzenethurok, Névjegy, Kilépés
    │   └── icon.rs                  # ikon és ICO rajzolása futásidőben
    ├── i18n/
    │   ├── mod.rs                   # Language (hu/uk/en), Text, teszt
    │   ├── messages.rs              # teljes fordítási kulcstár (3 nyelv)
    │   └── catalog.rs               # 22 kategória-előtag háromnyelvű nevei
    ├── models/                      # book, category, loan, member, settings, dashboard
    ├── db/                          # kapcsolat + migráció + adatelérés
    │   ├── mod.rs                   # connect(), connect_in_memory(), migrate()
    │   ├── books.rs                 # FTS5 keresés, szűrés, lapozás, címke-számítás
    │   ├── members.rs               # olvasójegy-generálás, adatlap
    │   ├── loans.rs                 # tranzakciós kiadás/visszavétel/hosszabbítás
    │   ├── reports.rs               # irányítópult, statisztikák
    │   └── categories.rs, settings.rs
    ├── services/
    │   ├── csv_import.rs            # robusztus importer + dry-run riport + tesztek
    │   └── export.rs                # UTF-8 BOM-os CSV export (3 nyelven)
    └── handlers/
        ├── mod.rs                   # Router + Lang extractor
        ├── api.rs                   # JSON API
        ├── importer.rs              # multipart feltöltés + letöltés
        └── ui.rs                    # beágyazott statikus kiszolgálás
```

## Fő funkciók / Головні функції / Main features

- **Irányítópult** – összesítők, kategória-megoszlás, lejárt/hamarosan lejáró figyelmeztetések
- **Katalógus** – FTS5 keresés (cirill + latin, ékezet-független), szűrés, rendezés, lapozás,
  új könyv automatikus jelzet-javaslattal, duplikálás, státusz, nyomtatható címke
- **Kölcsönzés** – gyors kiadás/visszavétel, `+14`/`+30` napos hosszabbítás,
  limit- és aktív-státusz-ellenőrzés, aktív/lejárt/előzmény fülek
- **Olvasók** – automatikus olvasójegy-szám (`OLV-000001`), adatlap teljes előzménnyel
- **Riportok / Leltár** – top könyvek, top olvasók, nyomtatható leltárív
- **Import / Export** – dry-run előnézet, duplikátum-stratégia (kihagyás/felülírás),
  problémás sorok riportja, UTF-8 BOM-os Excel-kompatibilis export
- **Beállítások** – kölcsönzési napok, limit, alapértelmezett nyelv, biztonsági mentés
- **Tálcaikon** (Windows) – jobb egérgombbal: *Megnyitás*, *Beállítások…*, *Névjegy*, *Kilépés*

## Licenc / Ліцензія / License

Ez a projekt az **MIT licenc** alatt érhető el – a teljes szöveg a
[LICENSE](LICENSE) fájlban található.

Röviden: szabadon használhatod, módosíthatod, terjesztheted és eladhatod,
akár kereskedelmi céllal is, feltéve hogy a szerzői jogi nyilatkozatot és a
licencszöveget megőrzöd. A szoftver **garancia nélkül** érhető el.

Цей проєкт поширюється за **ліцензією MIT** – повний текст у файлі
[LICENSE](LICENSE). Коротко: можна вільно використовувати, змінювати,
розповсюджувати та продавати, зокрема з комерційною метою, за умови
збереження повідомлення про авторські права та тексту ліцензії. Програмне
забезпечення надається **без жодних гарантій**.

This project is released under the **MIT License** – see the [LICENSE](LICENSE)
file for the full text. In short: you may freely use, modify, distribute and
sell it, including commercially, provided you keep the copyright notice and
the license text. The software is provided **without warranty**.

### Harmadik féltől származó csomagok / Сторонні пакети / Third-party crates

A projekt függőségei túlnyomórészt `MIT` vagy `MIT OR Apache-2.0` licencűek,
amelyek kompatibilisek az MIT licenccel. A teljes függőségi fa (317 csomag)
licencei ellenőrizve; az egyetlen nem engedékeny licencű csomag a tranzitív
`option-ext` (`MPL-2.0`), amely **módosítás nélkül**, crates.io-ról származó
bináris függőségként kerül felhasználásra – így nem keletkezik
forrásközzétételi kötelezettség a saját kódra nézve.

Залежності проєкту переважно під ліцензіями `MIT` або `MIT OR Apache-2.0`,
які сумісні з MIT. Усі ліцензії дерева залежностей (317 пакетів) перевірено;
єдиний пакет із недозвільною ліцензією — транзитивний `option-ext`
(`MPL-2.0`), який використовується **без змін** як бінарна залежність з
crates.io, тому зобов'язання щодо розкриття вихідного коду власного коду не
виникає.

The project's dependencies are predominantly `MIT` or `MIT OR Apache-2.0`,
both compatible with MIT. The full dependency tree (317 crates) was audited;
the only non-permissive crate is the transitive `option-ext` (`MPL-2.0`),
which is consumed **unmodified** as a binary dependency from crates.io, so it
imposes no source-disclosure obligation on this project's own code.
## Változásnapló (felülvizsgálat)

**Hibajavítások:** Unicode-barát olvasókeresés (cirill/ékezetes nevek), számszerű polckód-tartomány és
természetes rendezés, törölhető szám-/kategóriamezők szerkesztéskor, a „hamarosan lejár” a beállított
napot használja, helyi idő szerinti dátumok, valódi SQLite-mentés (`/api/backup`), 2 MiB feletti CSV
feltöltés, CSV-injekció elleni védelem az exportban, Host/Origin-ellenőrzés (CSRF/DNS-rebinding),
kölcsönzési előzménnyel rendelkező könyv nem törölhető, egy példány csak egyszer lehet kikölcsönözve
(adatbázis-szinten is), importnál az aktív kölcsönzés státusza nem íródik felül.

**Új felület:** oldalsáv-navigáció, világos/sötét/automatikus téma, élő keresés, rendezhető oszlopok,
részletező oldalpanel, valódi vonalkódos címkenyomtatás, húzással működő import, gyors visszavétel,
hash-alapú útválasztás (visszagomb), `/` gyorskeresés, mobilbarát elrendezés.

## Automatikus adatbázismentés

A **Beállítások → Automatikus adatbázismentés** szekcióban kapcsolható be. Állítható a gyakoriság
(1 órától 30 napig, órában vagy napban) és a megőrzött automatikus mentések száma (1–365).

* A mentés konzisztens SQLite-pillanatkép (`VACUUM INTO`), **zip-be csomagolva**, az adatbázis melletti
  `backups/` mappában (`data/backups/`): `prometheus-backup-ÉÉÉÉHHNN-ÓÓPPMM-auto.zip`.
* Az ütemező percenként ellenőriz; indulás után ~15 másodperccel is, így a kimaradt mentés pótlódik.
* A megőrzési szabály csak az **automatikus** mentéseket törli (a legrégebbieket); a „Mentés most”
  gombbal készített **kézi** mentéseket (`…-manual.zip`) a program sosem törli.
* A lista letöltési és törlési lehetőséget ad; az API: `GET/POST /api/backups`,
  `GET/DELETE /api/backups/{név}`.
* Visszaállítás: állítsa le a programot, csomagolja ki a zip-ből az `.sqlite` fájlt, és cserélje le vele a
  `data/library.sqlite` fájlt.

## Foglalások / várólista

Kikölcsönzött könyvre előjegyzés rögzíthető (könyvpanel → **Előjegyzés**). A várólista sorrendje a felvétel
sorrendje.

* **Visszavételkor figyelmeztetés:** ha a visszahozott könyvre van várakozó, a program felugró ablakban
  jelzi, kinek kell félretenni (név, olvasójegy, telefon/e-mail, határidő). Ez minden visszavételi útvonalon
  megjelenik (irányítópult, kölcsönzés, könyv- és olvasópanel, gyors visszavétel).
* **Félretartás:** a könyv a beállított ideig (alapértelmezés: 3 nap) az előjegyzőé. Ez idő alatt másnak nem
  adható ki; az előjegyzőnek kiadva a foglalás teljesül. A határidő lejártakor a foglalás lejár, és a
  következő várakozó lép elő (10 percenként, illetve minden listázáskor/kiadáskor ellenőrzi).
* **Szabályok:** csak kikölcsönzött (vagy másnak félretett) könyvre lehet előjegyezni; a nálam lévő könyvet
  nem jegyezheti elő saját magának; egy olvasó egy könyvet egyszer jegyezhet elő; olvasónként korlátozható a
  nyitott előjegyzések száma (alapértelmezés: 5); inaktív olvasó kimarad a sorból.
* **Felület:** *Kölcsönzés → Foglalások* fül, az irányítópulton az „Átvételre váró foglalások” kártya,
  a könyv- és olvasópanelen a várólista; lemondás bárhonnan.
* **Beállítások:** félretartás napjai, max. előjegyzés olvasónként.
* **API:** `GET/POST /api/reservations`, `POST /api/reservations/{id}/cancel`;
  `POST /api/loans/{id}/return` válasza tartalmazza a `reservation` mezőt, ha van várakozó.

### Adatbázis-változás (3. migráció)

A `migrations/20240103000000_reservations.sql` **kizárólag új objektumokat hoz létre** (`reservations` tábla
és négy index); a meglévő táblák (`books`, `members`, `loans`, `categories`, `settings`) szerkezete és
adatai nem módosulnak. A migráció induláskor automatikusan lefut, a meglévő adatbázis veszteség nélkül
frissül. A két új beállítás (`reservation_hold_days`, `max_reservations_per_member`) alapértéke a meglévő
`settings` táblába kerül. Ajánlott frissítés előtt mentést készíteni (Beállítások → Mentés most).

## Duplum-ellenőrzés új könyv felvételekor

Új könyv felvételekor (Katalógus → Új könyv) a program már gépelés közben ellenőrzi, van-e hasonló könyv a
katalógusban, és a mentés előtt figyelmeztet. A felvételt **nem tiltja** (egy címből több példány is lehet):
a Mentés gombra először a figyelmeztetés jelenik meg, ugyanazokkal az adatokkal a második kattintás
(„Mégis felveszem”) már rögzít. A találatból egy kattintással megnyitható a meglévő könyv.

* **Azonos ISBN:** a kötőjelek, szóközök és a 10/13 jegyű alak különbsége nem számít
  (`5-308-00287-8` ≙ `978-5-308-00287-1`).
* **Azonos cím:** kis/nagybetű, írásjelek és (latin) ékezetek nélkül összevetve.
* **Hasonló cím:** a szavak legalább 70%-a közös (a szórend nem számít); ha mindkét oldalon van szerző és
  nincs közös név, nem számít duplumnak.
* A találat mellett látszik, hogy a szerző azonos-e, a jelzet és a státusz is.
* **API:** `POST /api/books/check-duplicates` (`{title, author, isbn, exclude_id}`); csak tájékoztat.
* **Adatbázis-változás: nincs** – a meglévő oszlopokon és a `books_fts` indexen dolgozik.
