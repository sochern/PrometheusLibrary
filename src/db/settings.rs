//! Beállítások adatelérése.

use std::collections::HashMap;

use sqlx::SqlitePool;

use crate::error::{AppError, AppResult};
use crate::models::{SettingKey, Settings};

/// Minden beállítás nyers kulcs-érték formában.
pub async fn raw_map(pool: &SqlitePool) -> AppResult<HashMap<String, String>> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM settings")
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().collect())
}

/// Típusos beállításkészlet (hiányzó kulcsokra alapértékkel).
pub async fn load(pool: &SqlitePool) -> AppResult<Settings> {
    let map = raw_map(pool).await?;
    Ok(Settings::from_map(&map))
}

/// Egy kulcs írása (upsert).
pub async fn set(pool: &SqlitePool, key: SettingKey, value: &str) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key.as_str())
    .bind(value)
    .execute(pool)
    .await?;
    Ok(())
}

/// Több kulcs írása tranzakcióban.
pub async fn set_many(pool: &SqlitePool, pairs: &[(SettingKey, String)]) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    for (key, value) in pairs {
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(key.as_str())
        .bind(value)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Szám típusú beállítás olvasása alapértékkel.
pub async fn get_i64(pool: &SqlitePool, key: SettingKey) -> AppResult<i64> {
    let (value,): (String,) = sqlx::query_as("SELECT value FROM settings WHERE key = ?1")
        .bind(key.as_str())
        .fetch_optional(pool)
        .await?
        .unwrap_or_else(|| (key.default_value().to_string(),));

    value.trim().parse::<i64>().map_err(|_| {
        AppError::Internal(format!(
            "a {} beállítás nem szám: {value}",
            key.as_str()
        ))
    })
}

/// Hiányzó alapértelmezett kulcsok pótlása (védelem régi adatbázisokra).
pub async fn ensure_defaults(pool: &SqlitePool) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    for key in SettingKey::ALL {
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO NOTHING",
        )
        .bind(key.as_str())
        .bind(key.default_value())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
