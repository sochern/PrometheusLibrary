//! Adatbázis-réteg: kapcsolat, migrációk, beállítások és lekérdezés-segédek.

pub mod books;
pub mod categories;
pub mod loans;
pub mod members;
pub mod reports;
pub mod reservations;
pub mod settings;

#[cfg(test)]
mod integration_tests;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use crate::error::{AppError, AppResult};

/// A helyi (rendszer-időzónájú) pillanat. A kölcsönzési határidők a könyvtár
/// helyi napjaihoz igazodnak, nem az UTC-hez: éjfél körül az UTC-s dátum
/// egy nappal eltérne a könyvtáros által látottól.
pub fn now_local() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// A mai nap helyi időzóna szerint.
pub fn today_local() -> chrono::NaiveDate {
    now_local().date()
}

/// Alapértelmezett adatbázisfájl a `data/` könyvtárban.
pub fn default_db_path() -> PathBuf {
    PathBuf::from("data").join("library.sqlite")
}

/// Kapcsolódás (szükség esetén fájl és könyvtár létrehozásával) és migráció.
pub async fn connect(db_path: impl AsRef<Path>) -> AppResult<SqlitePool> {
    let db_path = db_path.as_ref();
    if let Some(parent) = db_path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", db_path.display()))
        .map_err(|e| AppError::Internal(format!("érvénytelen adatbázis-útvonal: {e}")))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(10));

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .acquire_timeout(std::time::Duration::from_secs(15))
        .connect_with(options)
        .await?;

    migrate(&pool).await?;
    Ok(pool)
}

/// Memóriabeli adatbázis tesztekhez (ugyanaz a migráció fut le rajta).
pub async fn connect_in_memory() -> AppResult<SqlitePool> {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")
        .map_err(|e| AppError::Internal(format!("érvénytelen memória-adatbázis: {e}")))?
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;

    migrate(&pool).await?;
    Ok(pool)
}

/// Beágyazott migrációk futtatása (`migrations/` mappa).
pub async fn migrate(pool: &SqlitePool) -> AppResult<()> {
    sqlx::migrate!("./migrations").run(pool).await?;
    Ok(())
}

/// A „drop” művelet eredménye (a visszajelzéshez).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropReport {
    /// Eldobott táblák száma (beleértve a nézeteket és triggereket is).
    pub tables: usize,
    /// Az eldobás előtt kiolvasott sorok száma.
    pub rows: i64,
}

/// Az adatbázis teljes kiürítése: minden tábla, nézet és trigger eldobása.
///
/// A művelet után **nem** futtat migrációt – a hívó dönti el, hogy
/// újraépíti-e a sémát (lásd [`drop_and_migrate`]). Az adatbázisfájl maga
/// megmarad; csak a benne lévő objektumok tűnnek el.
pub async fn drop_all(pool: &SqlitePool) -> AppResult<DropReport> {
    // Egyetlen kapcsolaton dolgozunk, mert a `PRAGMA foreign_keys` kapcsolat-
    // szintű, és a táblák eldobásához ideiglenesen ki kell kapcsolni.
    let mut conn = pool.acquire().await?;

    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master
         WHERE type = 'table' AND name NOT LIKE 'sqlite_%'
         ORDER BY name",
    )
    .fetch_all(&mut *conn)
    .await?;

    // Az FTS5 virtuális táblák árnyéktábláit (`*_data`, `*_idx`, …) nem
    // szabad külön eldobni: a virtuális tábla magával viszi őket.
    let virtuals: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master
         WHERE type = 'table' AND sql LIKE 'CREATE VIRTUAL TABLE%'",
    )
    .fetch_all(&mut *conn)
    .await?;

    let mut rows = 0i64;
    for table in &tables {
        let sql = format!("SELECT COUNT(*) FROM {}", quote_ident(table));
        let count: i64 = sqlx::query_scalar(&sql)
            .fetch_one(&mut *conn)
            .await
            .unwrap_or(0);
        rows += count;
    }

    // Idegen kulcsok kikapcsolása, hogy a sorrend ne számítson.
    sqlx::query("PRAGMA foreign_keys = OFF")
        .execute(&mut *conn)
        .await?;

    let mut dropped = 0usize;
    for (kind, name) in list_objects(&mut conn).await? {
        // Az árnyéktáblákat a virtuális tábla eldobása tünteti el.
        if kind == "table" && is_shadow_table(&name, &virtuals) {
            continue;
        }
        let sql = format!("DROP {kind} IF EXISTS {}", quote_ident(&name));
        sqlx::query(&sql).execute(&mut *conn).await?;
        dropped += 1;
    }

    // A `sqlite_sequence` csak akkor marad, ha maradt AUTOINCREMENT tábla;
    // ilyenkor nem baj, ha nem tűnt el.
    let _ = sqlx::query("DELETE FROM sqlite_sequence")
        .execute(&mut *conn)
        .await;

    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut *conn)
        .await?;

    drop(conn);

    Ok(DropReport {
        tables: dropped,
        rows,
    })
}

/// Kiürítés, majd a séma azonnali újraépítése (migrációkkal).
///
/// Így a hívó egy használható, üres adatbázist kap – az alapadatok
/// (22 kategória-előtag) ismét létrejönnek.
pub async fn drop_and_migrate(pool: &SqlitePool) -> AppResult<DropReport> {
    let report = drop_all(pool).await?;
    migrate(pool).await?;
    Ok(report)
}

/// A `sqlite_master`-ben nyilvántartott objektumok típus szerint.
async fn list_objects(conn: &mut sqlx::SqliteConnection) -> AppResult<Vec<(&'static str, String)>> {
    let mut objects: Vec<(&'static str, String)> = Vec::new();

    // A nézeteket és triggereket előbb, hogy ne hivatkozzanak hiányzó táblákra.
    let views: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master
         WHERE type = 'view' AND name NOT LIKE 'sqlite_%'",
    )
    .fetch_all(&mut *conn)
    .await?;
    objects.extend(views.into_iter().map(|name| ("VIEW", name)));

    let triggers: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master
         WHERE type = 'trigger' AND name NOT LIKE 'sqlite_%'",
    )
    .fetch_all(&mut *conn)
    .await?;
    objects.extend(triggers.into_iter().map(|name| ("TRIGGER", name)));

    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master
         WHERE type = 'table' AND name NOT LIKE 'sqlite_%'
         ORDER BY name",
    )
    .fetch_all(&mut *conn)
    .await?;
    objects.extend(tables.into_iter().map(|name| ("TABLE", name)));

    Ok(objects)
}

/// `true`, ha `name` egy FTS5 virtuális tábla árnyéktáblája.
fn is_shadow_table(name: &str, virtuals: &[String]) -> bool {
    virtuals.iter().any(|v| name.starts_with(&format!("{v}_")))
}

/// SQLite-azonosító idézőjelek közé tétele (a beágyazott `"` duplázásával).
fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn drop_all_removes_every_table() {
        let pool = connect_in_memory().await.expect("memória-adatbázis");

        // Legyen mit eldobni.
        sqlx::query(
            "INSERT INTO members (card_number, full_name, is_active) VALUES ('T-1', 'Teszt', 1)",
        )
        .execute(&pool)
        .await
        .expect("olvasó beszúrása");

        let report = drop_all(&pool).await.expect("drop");
        assert!(report.tables > 0, "legalább egy tábla eltűnt");

        let left: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        )
        .fetch_one(&pool)
        .await
        .expect("számlálás");
        assert_eq!(left, 0, "minden tábla eltűnt");
    }

    #[test]
    fn shadow_tables_are_recognised() {
        let virtuals = vec!["books_fts".to_string()];
        assert!(is_shadow_table("books_fts_data", &virtuals));
        assert!(is_shadow_table("books_fts_idx", &virtuals));
        assert!(is_shadow_table("books_fts_config", &virtuals));
        assert!(
            !is_shadow_table("books_fts", &virtuals),
            "a virtuális tábla nem árnyék"
        );
        assert!(!is_shadow_table("books", &virtuals));
        assert!(!is_shadow_table("members", &virtuals));
    }

    #[test]
    fn identifiers_are_quoted_safely() {
        assert_eq!(quote_ident("books"), "\"books\"");
        assert_eq!(quote_ident("we\"ird"), "\"we\"\"ird\"");
    }

    #[tokio::test]
    async fn drop_and_migrate_rebuilds_schema_and_seed_data() {
        let pool = connect_in_memory().await.expect("memória-adatbázis");
        sqlx::query(
            "INSERT INTO members (card_number, full_name, is_active) VALUES ('T-2', 'Teszt', 1)",
        )
        .execute(&pool)
        .await
        .expect("olvasó beszúrása");

        drop_and_migrate(&pool).await.expect("drop + migráció");

        // Az adat eltűnt, de a séma és az alap kategóriák újra létrejöttek.
        let members: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM members")
            .fetch_one(&pool)
            .await
            .expect("olvasók száma");
        assert_eq!(members, 0, "az olvasók törlődtek");

        let categories: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM categories")
            .fetch_one(&pool)
            .await
            .expect("kategóriák száma");
        assert_eq!(categories, 22, "a 22 kategória újra létrejött");

        // A nézet és a triggerek is visszaálltak.
        let triggers: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger'")
                .fetch_one(&pool)
                .await
                .expect("triggerek");
        assert!(triggers > 0, "a triggerek újra létrejöttek");
    }
}
