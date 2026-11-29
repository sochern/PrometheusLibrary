# Projekt szabályok
- Nyelv: Rust (2021 edition), teljes async támogatás (`tokio`).
- Web framework: `axum`, adatbázis: `sqlx` (SQLite, beágyazott migrációkkal).
- Tilos `todo!()`, `unimplemented!()` vagy hiányos kódrészletek hagyása.
- Minden felhasználói felületi szövegnek és hibaüzenetnek támogatnia kell a magyar (`hu`), ukrán (`uk`) és angol (`en`) nyelvet.
- A `dbo.booksukr.csv` egy valódi, zajos adatforrás (elírt `pegecount` oszlop, többsoros mezők, üres sorok, piszkos évszámok/ISBN-ek) – az importálónak hibatűrőnek kell lennie.