//! Könyvek adatelérése: keresés, szűrés, lapozás, felvétel és módosítás.

use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use crate::error::{AppError, AppResult};
use crate::models::{
    Book, BookFilter, BookLabel, BookListItem, BookPatch, BookStatus, NewBook, Page,
};

/// Oszloplista a `books` + `categories` illesztett listanézethez.
const LIST_COLUMNS: &str = "b.id, b.legacy_id, b.title, b.author, b.publisher, b.publish_year,
    b.publish_date_raw, b.page_count, b.illustrator, b.isbn, b.note, b.location_code,
    b.category_prefix, b.status, b.created_at, b.updated_at,
    c.name_uk AS category_uk, c.name_hu AS category_hu, c.name_en AS category_en,
    (SELECT COUNT(*) FROM loans l WHERE l.book_id = b.id AND l.returned_at IS NULL)
        AS active_loans";

/// FTS5 keresőkifejezés biztonságos idézőjelezése (idézőjel-escape).
///
/// A felhasználói bemenetet nem adjuk át nyersen a `MATCH`-nek: minden
/// token külön, idézőjelbe zárt prefix-kifejezésként kerül be, így az
/// FTS5 operátorok (`*`, `"`, `NEAR`, `-`) nem tudják elrontani a lekérdezést.
pub fn fts_query(input: &str) -> Option<String> {
    let tokens: Vec<String> = input
        .split_whitespace()
        .map(|t| {
            t.trim_matches(|c: char| matches!(c, '"' | '\'' | '*' | '(' | ')' | '-' | '+' | '^'))
        })
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.replace('"', "\"\"")))
        .collect();

    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" AND "))
    }
}

/// Szűrt, lapozott könyvlista.
pub async fn list(pool: &SqlitePool, filter: &BookFilter) -> AppResult<Page<BookListItem>> {
    let fts = filter.q.as_deref().and_then(fts_query);

    // Az FTS-szűrést a `push_filters` végzi (`id IN (SELECT rowid ...)`), külön
    // JOIN nem kell hozzá.
    let mut count_qb: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT COUNT(*) FROM books b ");
    push_filters(&mut count_qb, filter, fts.as_deref());

    let total: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;

    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT ");
    qb.push(LIST_COLUMNS);
    qb.push(" FROM books b LEFT JOIN categories c ON c.prefix = b.category_prefix ");
    push_filters(&mut qb, filter, fts.as_deref());

    qb.push(" ORDER BY ");
    qb.push(filter.order_clause());
    qb.push(" LIMIT ").push_bind(filter.per_page());
    qb.push(" OFFSET ").push_bind(filter.offset());

    let items = qb.build_query_as::<BookListItem>().fetch_all(pool).await?;

    Ok(Page::new(items, total, filter.page(), filter.per_page()))
}

fn push_filters(qb: &mut QueryBuilder<Sqlite>, filter: &BookFilter, fts: Option<&str>) {
    qb.push(" WHERE 1 = 1 ");

    if let Some(q) = fts {
        qb.push(" AND b.id IN (SELECT rowid FROM books_fts WHERE books_fts MATCH ")
            .push_bind(q.to_string())
            .push(") ");
    }
    if let Some(category) = filter.category.as_deref().filter(|c| !c.trim().is_empty()) {
        qb.push(" AND b.category_prefix = ")
            .push_bind(category.to_string());
    }
    if let Some(status) = filter.status {
        qb.push(" AND b.status = ")
            .push_bind(status.as_str().to_string());
    }
    if let Some(from) = filter.year_from {
        qb.push(" AND b.publish_year >= ").push_bind(from);
    }
    if let Some(to) = filter.year_to {
        qb.push(" AND b.publish_year <= ").push_bind(to);
    }
    push_location_range(
        qb,
        "b.location_code",
        filter.location_from.as_deref(),
        filter.location_to.as_deref(),
    );
}

/// Egy jelzet előtagra és sorszámra bontva (`"Лі 147"` → `("Лі", 147)`).
pub fn parse_location(code: &str) -> Option<(String, i64)> {
    let code = code.trim();
    let prefix_part = code.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &code[prefix_part.len()..];
    if digits.is_empty() {
        return None;
    }
    let number = digits.parse::<i64>().ok()?;
    Some((prefix_part.trim().to_string(), number))
}

/// SQL-kifejezés: a jelzet számmá alakított, záró számjegyes része.
fn location_number_sql(column: &str) -> String {
    format!("CAST(substr({column}, length(rtrim({column}, '0123456789')) + 1) AS INTEGER)")
}

/// SQL-kifejezés: a jelzet szöveges előtagja (a záró számjegyek nélkül).
fn location_prefix_sql(column: &str) -> String {
    format!("trim(rtrim({column}, '0123456789'))")
}

/// Jelzet-tartomány szűrése. Ha mindkét végpont azonos előtagú, számszerű
/// jelzet (`Лі 50` – `Лі 120`), a sorszám alapján szűr; a szöveges összehasonlítás
/// ugyanis hibás volna (`"Лі 120" < "Лі 50"`). Egyéb esetben szövegesen szűr.
fn push_location_range(
    qb: &mut QueryBuilder<Sqlite>,
    column: &str,
    from: Option<&str>,
    to: Option<&str>,
) {
    let from = from.map(str::trim).filter(|s| !s.is_empty());
    let to = to.map(str::trim).filter(|s| !s.is_empty());

    let from_loc = from.and_then(parse_location);
    let to_loc = to.and_then(parse_location);

    let same_prefix = match (&from_loc, &to_loc) {
        (Some((a, _)), Some((b, _))) => a == b,
        _ => true,
    };

    let numeric_prefix = from_loc
        .as_ref()
        .or(to_loc.as_ref())
        .map(|(prefix, _)| prefix.clone());

    if let (true, Some(prefix)) = (same_prefix, numeric_prefix) {
        if (from.is_some() && from_loc.is_none()) || (to.is_some() && to_loc.is_none()) {
            // Az egyik végpont nem számszerű – szöveges összehasonlítás.
        } else {
            qb.push(format!(" AND {} = ", location_prefix_sql(column)))
                .push_bind(prefix);
            if let Some((_, n)) = from_loc {
                qb.push(format!(" AND {} >= ", location_number_sql(column)))
                    .push_bind(n);
            }
            if let Some((_, n)) = to_loc {
                qb.push(format!(" AND {} <= ", location_number_sql(column)))
                    .push_bind(n);
            }
            return;
        }
    }

    if let Some(from) = from {
        qb.push(format!(" AND {column} >= "))
            .push_bind(from.to_string());
    }
    if let Some(to) = to {
        qb.push(format!(" AND {column} <= "))
            .push_bind(to.to_string());
    }
}

/// „Természetes” rendezés a jelzetre: előbb az előtag, aztán a sorszám számként
/// (`Лі 99` megelőzi a `Лі 100`-at).
pub fn location_order_sql(column: &str, dir: &str) -> String {
    format!(
        "{prefix} COLLATE NOCASE {dir}, {number} {dir}, {column} {dir}",
        prefix = location_prefix_sql(column),
        number = location_number_sql(column),
    )
}

/// Egy könyv azonosító alapján.
pub async fn get(pool: &SqlitePool, id: i64) -> AppResult<Book> {
    sqlx::query_as::<_, Book>(
        "SELECT id, legacy_id, title, author, publisher, publish_year, publish_date_raw,
                page_count, illustrator, isbn, note, location_code, category_prefix,
                status, created_at, updated_at
         FROM books WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::not_found("err_book_not_found"))
}

/// Régi (CSV-s) azonosító alapján.
pub async fn get_by_legacy_id(pool: &SqlitePool, legacy_id: i64) -> AppResult<Option<Book>> {
    let row = sqlx::query_as::<_, Book>(
        "SELECT id, legacy_id, title, author, publisher, publish_year, publish_date_raw,
                page_count, illustrator, isbn, note, location_code, category_prefix,
                status, created_at, updated_at
         FROM books WHERE legacy_id = ?1",
    )
    .bind(legacy_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Jelzet alapján (pl. `Лі 147`).
pub async fn get_by_location(pool: &SqlitePool, location: &str) -> AppResult<Option<Book>> {
    let row = sqlx::query_as::<_, Book>(
        "SELECT id, legacy_id, title, author, publisher, publish_year, publish_date_raw,
                page_count, illustrator, isbn, note, location_code, category_prefix,
                status, created_at, updated_at
         FROM books WHERE location_code = ?1",
    )
    .bind(location.trim())
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Új könyv beszúrása, visszaadja az új azonosítót.
///
/// Bármely `sqlx` végrehajtóval működik (`&SqlitePool` vagy tranzakció), így az
/// importer egyetlen tranzakcióban szúrhatja be a teljes köteg könyvet.
pub async fn insert<'e, E>(executor: E, new: &NewBook) -> AppResult<i64>
where
    E: sqlx::Executor<'e, Database = Sqlite>,
{
    // A cím nem kötelező: a hiányos (zajos forrásból származó) sorok is
    // importálhatók, a cím ilyenkor üresen marad.
    let title = new.title.trim();

    let result = sqlx::query(
        "INSERT INTO books (legacy_id, title, author, publisher, publish_year, publish_date_raw,
                            page_count, illustrator, isbn, note, location_code, category_prefix, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    )
    .bind(new.legacy_id)
    .bind(title)
    .bind(normalize_opt(&new.author))
    .bind(normalize_opt(&new.publisher))
    .bind(new.publish_year)
    .bind(normalize_opt(&new.publish_date_raw))
    .bind(new.page_count)
    .bind(normalize_opt(&new.illustrator))
    .bind(normalize_opt(&new.isbn))
    .bind(normalize_opt(&new.note))
    .bind(normalize_opt(&new.location_code))
    .bind(normalize_opt(&new.category_prefix))
    .bind(new.status.unwrap_or(BookStatus::Available).as_str())
    .execute(executor)
    .await?;

    Ok(result.last_insert_rowid())
}

/// Részleges módosítás – csak a megadott mezők íródnak felül.
pub async fn update(pool: &SqlitePool, id: i64, patch: &BookPatch) -> AppResult<()> {
    let existing = get(pool, id).await?;

    // A cím nem kötelező – üres érték is menthető.
    let title = match patch.title.as_deref() {
        Some(t) => t.trim().to_string(),
        None => existing.title,
    };

    sqlx::query(
        "UPDATE books SET legacy_id = ?2, title = ?3, author = ?4, publisher = ?5,
                publish_year = ?6, publish_date_raw = ?7, page_count = ?8, illustrator = ?9,
                isbn = ?10, note = ?11, location_code = ?12, category_prefix = ?13, status = ?14,
                updated_at = datetime('now')
         WHERE id = ?1",
    )
    .bind(id)
    .bind(patch.legacy_id.or(existing.legacy_id))
    .bind(title)
    .bind(merge(&existing.author, &patch.author))
    .bind(merge(&existing.publisher, &patch.publisher))
    .bind(patch.publish_year.or(existing.publish_year))
    .bind(merge(&existing.publish_date_raw, &patch.publish_date_raw))
    .bind(patch.page_count.or(existing.page_count))
    .bind(merge(&existing.illustrator, &patch.illustrator))
    .bind(merge(&existing.isbn, &patch.isbn))
    .bind(merge(&existing.note, &patch.note))
    .bind(merge(&existing.location_code, &patch.location_code))
    .bind(merge(&existing.category_prefix, &patch.category_prefix))
    .bind(patch.status.unwrap_or(existing.status).as_str())
    .execute(pool)
    .await?;
    Ok(())
}

/// Teljes cseréje a szerkeszthető mezőknek (`PUT` szemantika).
///
/// A `update` (PATCH) a hiányzó mezőket megtartja, ezért egy már kitöltött
/// szám- vagy kategóriamezőt nem lehetett vele törölni. Itt a megadott érték
/// (akár `NULL`) kerül az adatbázisba; csak az állapot marad meg, ha nincs megadva.
pub async fn replace(pool: &SqlitePool, id: i64, new: &NewBook) -> AppResult<()> {
    let existing = get(pool, id).await?;

    sqlx::query(
        "UPDATE books SET legacy_id = ?2, title = ?3, author = ?4, publisher = ?5,
                publish_year = ?6, publish_date_raw = ?7, page_count = ?8, illustrator = ?9,
                isbn = ?10, note = ?11, location_code = ?12, category_prefix = ?13, status = ?14,
                updated_at = datetime('now')
         WHERE id = ?1",
    )
    .bind(id)
    .bind(new.legacy_id)
    .bind(new.title.trim())
    .bind(normalize_opt(&new.author))
    .bind(normalize_opt(&new.publisher))
    .bind(new.publish_year)
    .bind(normalize_opt(&new.publish_date_raw))
    .bind(new.page_count)
    .bind(normalize_opt(&new.illustrator))
    .bind(normalize_opt(&new.isbn))
    .bind(normalize_opt(&new.note))
    .bind(normalize_opt(&new.location_code))
    .bind(normalize_opt(&new.category_prefix))
    .bind(new.status.unwrap_or(existing.status).as_str())
    .execute(pool)
    .await?;
    Ok(())
}

/// Státusz beállítása (selejtezés, sérült, elveszett, stb.).
pub async fn set_status(pool: &SqlitePool, id: i64, status: BookStatus) -> AppResult<()> {
    let affected =
        sqlx::query("UPDATE books SET status = ?2, updated_at = datetime('now') WHERE id = ?1")
            .bind(id)
            .bind(status.as_str())
            .execute(pool)
            .await?
            .rows_affected();

    if affected == 0 {
        return Err(AppError::not_found("err_book_not_found"));
    }

    // A kézzel újra szabaddá tett könyv a várólista elejére kerül.
    if status == BookStatus::Available {
        super::reservations::promote_if_available(pool, id).await?;
    }
    Ok(())
}

/// Törlés.
pub async fn delete(pool: &SqlitePool, id: i64) -> AppResult<()> {
    // Kölcsönözve lévő példány nem törölhető: a kölcsönzés rekordja
    // kaszkádolva eltűnne, és a könyv elvesznék nyilvántartás nélkül.
    if super::loans::active_for_book(pool, id).await?.is_some() {
        return Err(AppError::conflict("err_book_has_active_loans"));
    }

    // A kölcsönzési előzmény sem veszhet el csendben (a séma kaszkádolna):
    // kölcsönzött múltú példányt selejtezni (archívum) kell, nem törölni.
    let (history,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM loans WHERE book_id = ?1")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if history > 0 {
        return Err(AppError::conflict("err_book_has_history"));
    }

    let affected = sqlx::query("DELETE FROM books WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?
        .rows_affected();

    if affected == 0 {
        return Err(AppError::not_found("err_book_not_found"));
    }
    Ok(())
}

/// Új példány létrehozása egy meglévő könyv adataiból (új jelzettel).
pub async fn duplicate(pool: &SqlitePool, id: i64, new_location: Option<String>) -> AppResult<i64> {
    let source = get(pool, id).await?;

    let location = match new_location {
        Some(loc) if !loc.trim().is_empty() => loc.trim().to_string(),
        _ => match source.category_prefix.as_deref() {
            Some(prefix) => next_free_location(pool, prefix).await?,
            None => source.location_code.clone().unwrap_or_default(),
        },
    };

    let new = NewBook {
        legacy_id: None,
        title: source.title,
        author: source.author,
        publisher: source.publisher,
        publish_year: source.publish_year,
        publish_date_raw: source.publish_date_raw,
        page_count: source.page_count,
        illustrator: source.illustrator,
        isbn: source.isbn,
        note: source.note,
        category_prefix: source.category_prefix,
        location_code: Some(location),
        status: Some(BookStatus::Available),
    };
    insert(pool, &new).await
}

/// A következő szabad jelzet egy kategóriában (pl. `Лі 840` → `Лі 841`).
pub async fn next_free_location(pool: &SqlitePool, prefix: &str) -> AppResult<String> {
    let prefix = prefix.trim();
    if prefix.is_empty() {
        return Err(
            AppError::bad_request("err_invalid_request").with_detail("hiányzó kategória-előtag")
        );
    }

    let rows: Vec<(Option<String>,)> =
        sqlx::query_as("SELECT location_code FROM books WHERE category_prefix = ?1")
            .bind(prefix)
            .fetch_all(pool)
            .await?;

    let max = rows
        .iter()
        .filter_map(|(loc,)| loc.as_deref())
        .filter_map(|loc| loc.rsplit_once(char::is_whitespace))
        .filter_map(|(_, num)| num.trim().parse::<i64>().ok())
        .max()
        .unwrap_or(0);

    Ok(format!("{} {}", prefix, max + 1))
}

/// Címkéhez szükséges adatok.
pub async fn label(pool: &SqlitePool, id: i64) -> AppResult<BookLabel> {
    let row = sqlx::query_as::<_, BookLabel>(
        "SELECT id, title, author, location_code, category_prefix, isbn FROM books WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    row.ok_or_else(|| AppError::not_found("err_book_not_found"))
}

/// Leltárhoz: könyvek kategória vagy jelzet-tartomány szerint (lapozás nélkül).
pub async fn inventory(
    pool: &SqlitePool,
    category: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
) -> AppResult<Vec<Book>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT id, legacy_id, title, author, publisher, publish_year, publish_date_raw,
                page_count, illustrator, isbn, note, location_code, category_prefix,
                status, created_at, updated_at
         FROM books WHERE 1 = 1 ",
    );

    if let Some(c) = category.filter(|c| !c.trim().is_empty()) {
        qb.push(" AND category_prefix = ")
            .push_bind(c.trim().to_string());
    }
    push_location_range(&mut qb, "location_code", from, to);
    qb.push(" ORDER BY ");
    qb.push(location_order_sql("location_code", "ASC"));
    qb.push(", id ");

    let rows = qb.build_query_as::<Book>().fetch_all(pool).await?;
    Ok(rows)
}

/// Összes könyv exportáláshoz (opcionális szűrővel).
pub async fn all_filtered(pool: &SqlitePool, filter: &BookFilter) -> AppResult<Vec<Book>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT b.id, b.legacy_id, b.title, b.author, b.publisher, b.publish_year,
                b.publish_date_raw, b.page_count, b.illustrator, b.isbn, b.note,
                b.location_code, b.category_prefix, b.status, b.created_at, b.updated_at
         FROM books b ",
    );
    push_filters(
        &mut qb,
        filter,
        filter.q.as_deref().and_then(fts_query).as_deref(),
    );
    qb.push(" ORDER BY ");
    qb.push(location_order_sql("b.location_code", "ASC"));
    qb.push(", b.id ");
    let rows = qb.build_query_as::<Book>().fetch_all(pool).await?;
    Ok(rows)
}

/// Egyszerű darabszám státusz szerint.
pub async fn count_by_status(pool: &SqlitePool) -> AppResult<Vec<(String, i64)>> {
    let rows: Vec<(String, i64)> =
        sqlx::query_as("SELECT status, COUNT(*) FROM books GROUP BY status")
            .fetch_all(pool)
            .await?;
    Ok(rows)
}

fn normalize_opt(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn merge(existing: &Option<String>, patch: &Option<String>) -> Option<String> {
    match patch {
        Some(v) => normalize_opt(&Some(v.clone())),
        None => existing.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fts_query_quotes_tokens() {
        let q = fts_query("Кобзар Шевченко").expect("van kifejezés");
        assert_eq!(q, "\"Кобзар\"* AND \"Шевченко\"*");
    }

    #[test]
    fn fts_query_escapes_operators() {
        let q = fts_query("Кобзар* \"NEAR\" -По").expect("van kifejezés");
        assert!(q.contains("\"Кобзар\"*"));
        assert!(q.contains("\"NEAR\"*"));
        assert!(q.contains("\"По\"*"));
        assert!(!q.contains(" AND -"));
    }

    #[test]
    fn fts_query_is_none_for_blank_input() {
        assert_eq!(fts_query("   "), None);
        assert_eq!(fts_query(""), None);
        assert_eq!(fts_query("  \"  "), None);
    }

    #[test]
    fn merge_keeps_existing_value_on_none() {
        let existing = Some("meglévő".to_string());
        assert_eq!(merge(&existing, &None), Some("meglévő".to_string()));
    }

    #[test]
    fn merge_clears_value_on_empty_patch() {
        let existing = Some("meglévő".to_string());
        assert_eq!(merge(&existing, &Some("  ".to_string())), None);
    }
}
