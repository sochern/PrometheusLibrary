//! Kategóriák adatelérése.

use sqlx::{Sqlite, SqlitePool};

use crate::error::AppResult;
use crate::i18n::catalog;
use crate::models::{Category, NewCategory};

/// Összes kategória rendezett listája.
pub async fn list(pool: &SqlitePool) -> AppResult<Vec<Category>> {
    let rows = sqlx::query_as::<_, Category>(
        "SELECT prefix, name_uk, name_hu, name_en, sort_order
         FROM categories
         ORDER BY sort_order, prefix",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Egy kategória előtag alapján.
pub async fn get(pool: &SqlitePool, prefix: &str) -> AppResult<Option<Category>> {
    let row = sqlx::query_as::<_, Category>(
        "SELECT prefix, name_uk, name_hu, name_en, sort_order
         FROM categories WHERE prefix = ?1",
    )
    .bind(prefix)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Új kategória beszúrása (idempotens).
pub async fn insert<'e, E>(executor: E, category: &NewCategory) -> AppResult<()>
where
    E: sqlx::Executor<'e, Database = Sqlite>,
{
    sqlx::query(
        "INSERT INTO categories (prefix, name_uk, name_hu, name_en, sort_order)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(prefix) DO NOTHING",
    )
    .bind(&category.prefix)
    .bind(&category.name_uk)
    .bind(&category.name_hu)
    .bind(&category.name_en)
    .bind(category.sort_order)
    .execute(executor)
    .await?;
    Ok(())
}

/// Ismeretlen előtag felvétele: ha szerepel a beépített katalógusban, a
/// háromnyelvű nevet használja, egyébként az előtagot mindhárom nyelven.
///
/// Visszaadja `true`-t, ha új sor került be.
pub async fn ensure(pool: &SqlitePool, prefix: &str) -> AppResult<bool> {
    let prefix = prefix.trim();
    if prefix.is_empty() {
        return Ok(false);
    }
    if get(pool, prefix).await?.is_some() {
        return Ok(false);
    }

    let category = match catalog::lookup(prefix) {
        Some((hu, uk, en)) => NewCategory {
            prefix: prefix.to_string(),
            name_hu: hu.to_string(),
            name_uk: uk.to_string(),
            name_en: en.to_string(),
            sort_order: catalog::sort_order(prefix).unwrap_or(999) as i64,
        },
        None => NewCategory::placeholder(prefix),
    };

    insert(pool, &category).await?;
    Ok(true)
}

/// Darabszám.
pub async fn count(pool: &SqlitePool) -> AppResult<i64> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM categories")
        .fetch_one(pool)
        .await?;
    Ok(n)
}

/// Minden előtag, amely a beépített katalógusban van, de még hiányzik a sémából.
pub async fn missing_builtin_prefixes(pool: &SqlitePool) -> AppResult<Vec<&'static str>> {
    let existing = list(pool).await?;
    let have: std::collections::HashSet<&str> =
        existing.iter().map(|c| c.prefix.as_str()).collect();
    Ok(catalog::CATEGORY_PREFIXES
        .iter()
        .map(|(prefix, ..)| *prefix)
        .filter(|p| !have.contains(p))
        .collect())
}
