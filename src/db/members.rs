//! Olvasók adatelérése.

use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use crate::error::{AppError, AppResult};
use crate::models::member::generate_card_number;
use crate::models::{Member, MemberDetail, MemberPatch, NewMember, Page};

/// Lapozott, kereshető olvasólista.
pub async fn list(
    pool: &SqlitePool,
    q: Option<&str>,
    active_only: bool,
    page: i64,
    per_page: i64,
) -> AppResult<Page<Member>> {
    let page = page.max(1);
    let per_page = per_page.clamp(1, 200);
    let offset = (page - 1) * per_page;

    let mut count_qb: QueryBuilder<Sqlite> =
        QueryBuilder::new("SELECT COUNT(*) FROM members WHERE 1=1 ");
    push_search(&mut count_qb, q, active_only);
    let total: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;

    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT id, card_number, full_name, email, phone, address, notes, is_active, created_at
         FROM members WHERE 1=1 ",
    );
    push_search(&mut qb, q, active_only);
    qb.push(" ORDER BY full_name COLLATE NOCASE ");
    qb.push(" LIMIT ").push_bind(per_page);
    qb.push(" OFFSET ").push_bind(offset);

    let items = qb.build_query_as::<Member>().fetch_all(pool).await?;
    Ok(Page::new(items, total, page, per_page))
}

fn push_search(qb: &mut QueryBuilder<Sqlite>, q: Option<&str>, active_only: bool) {
    if active_only {
        qb.push(" AND is_active = 1 ");
    }
    if let Some(term) = q.map(str::trim).filter(|s| !s.is_empty()) {
        push_term(qb, term);
    }
}

/// Keresőfeltétel: FTS5 (Unicode-barát, kis/nagybetű- és ékezetfüggetlen),
/// kiegészítve az olvasójegy-szám részleges egyezésével.
///
/// Az SQLite `LOWER()`/`LIKE` csak ASCII-ra működik kis/nagybetű-függetlenül,
/// ezért cirill és ékezetes nevekre nem használható.
fn push_term(qb: &mut QueryBuilder<Sqlite>, term: &str) {
    qb.push(" AND (");
    if let Some(fts) = super::books::fts_query(term) {
        qb.push("id IN (SELECT rowid FROM members_fts WHERE members_fts MATCH ")
            .push_bind(fts)
            .push(") OR ");
    }
    qb.push("card_number LIKE ")
        .push_bind(format!("%{}%", term.replace(['%', '_'], "")))
        .push(") ");
}

/// Egy olvasó azonosító alapján.
pub async fn get(pool: &SqlitePool, id: i64) -> AppResult<Member> {
    sqlx::query_as::<_, Member>(
        "SELECT id, card_number, full_name, email, phone, address, notes, is_active, created_at
         FROM members WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::not_found("err_member_not_found"))
}

/// Olvasó olvasójegyszám alapján.
pub async fn get_by_card(pool: &SqlitePool, card_number: &str) -> AppResult<Option<Member>> {
    let row = sqlx::query_as::<_, Member>(
        "SELECT id, card_number, full_name, email, phone, address, notes, is_active, created_at
         FROM members WHERE card_number = ?1",
    )
    .bind(card_number.trim())
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Keresés kártyaszámra vagy névre (gyors kiadáshoz), maximum `limit` találat.
pub async fn search(pool: &SqlitePool, term: &str, limit: i64) -> AppResult<Vec<Member>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT id, card_number, full_name, email, phone, address, notes, is_active, created_at
         FROM members WHERE 1=1 ",
    );
    let term = term.trim();
    if !term.is_empty() {
        push_term(&mut qb, term);
    }
    qb.push(" ORDER BY is_active DESC, full_name COLLATE NOCASE LIMIT ")
        .push_bind(limit.clamp(1, 100));
    let rows = qb.build_query_as::<Member>().fetch_all(pool).await?;
    Ok(rows)
}

/// Új olvasó beszúrása; automatikus olvasójegyszám, ha nincs megadva.
pub async fn insert(pool: &SqlitePool, new: &NewMember) -> AppResult<i64> {
    // A név nem kötelező – hiányos adatokkal is létrehozható olvasó.
    let full_name = new.full_name.trim();

    let card_number = match new
        .card_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(card) => card.to_string(),
        None => generate_card_number(next_sequence(pool).await?),
    };

    if get_by_card(pool, &card_number).await?.is_some() {
        return Err(AppError::conflict("err_duplicate_card")
            .with_detail(format!("olvasójegy: {card_number}")));
    }

    let result = sqlx::query(
        "INSERT INTO members (card_number, full_name, email, phone, address, notes, is_active)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(&card_number)
    .bind(full_name)
    .bind(normalize_opt(&new.email))
    .bind(normalize_opt(&new.phone))
    .bind(normalize_opt(&new.address))
    .bind(normalize_opt(&new.notes))
    .bind(if new.is_active.unwrap_or(true) { 1 } else { 0 })
    .execute(pool)
    .await?;

    Ok(result.last_insert_rowid())
}

/// Következő olvasójegy-sorszám.
async fn next_sequence(pool: &SqlitePool) -> AppResult<i64> {
    let (max_id,): (Option<i64>,) = sqlx::query_as("SELECT MAX(id) FROM members")
        .fetch_one(pool)
        .await?;
    Ok(max_id.unwrap_or(0) + 1)
}

/// Részleges módosítás.
pub async fn update(pool: &SqlitePool, id: i64, patch: &MemberPatch) -> AppResult<()> {
    let existing = get(pool, id).await?;

    // A név nem kötelező – üres érték is menthető.
    let full_name = match patch.full_name.as_deref() {
        Some(n) => n.trim().to_string(),
        None => existing.full_name,
    };

    let card_number = match patch
        .card_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(card) => {
            if let Some(other) = get_by_card(pool, card).await? {
                if other.id != id {
                    return Err(AppError::conflict("err_duplicate_card")
                        .with_detail(format!("olvasójegy: {card}")));
                }
            }
            card.to_string()
        }
        None => existing.card_number,
    };

    let is_active = patch.is_active.unwrap_or(existing.is_active != 0);

    sqlx::query(
        "UPDATE members SET card_number = ?2, full_name = ?3, email = ?4, phone = ?5,
                address = ?6, notes = ?7, is_active = ?8
         WHERE id = ?1",
    )
    .bind(id)
    .bind(card_number)
    .bind(full_name)
    .bind(merge(&existing.email, &patch.email))
    .bind(merge(&existing.phone, &patch.phone))
    .bind(merge(&existing.address, &patch.address))
    .bind(merge(&existing.notes, &patch.notes))
    .bind(if is_active { 1 } else { 0 })
    .execute(pool)
    .await?;
    Ok(())
}

/// Aktiválás / deaktiválás.
pub async fn set_active(pool: &SqlitePool, id: i64, active: bool) -> AppResult<()> {
    let affected = sqlx::query("UPDATE members SET is_active = ?2 WHERE id = ?1")
        .bind(id)
        .bind(if active { 1 } else { 0 })
        .execute(pool)
        .await?
        .rows_affected();

    if affected == 0 {
        return Err(AppError::not_found("err_member_not_found"));
    }
    Ok(())
}

/// Olvasó törlése a lezárt kölcsönzési előzményeivel együtt.
///
/// Aktív kölcsönzés esetén nem törölhető, különben a könyv kölcsönzött
/// státuszban maradna nyilvántartás nélkül.
pub async fn delete(pool: &SqlitePool, id: i64) -> AppResult<()> {
    get(pool, id).await?;

    let active = active_loan_count(pool, id).await?;
    if active > 0 {
        return Err(AppError::conflict("err_member_has_active_loans")
            .with_detail(format!("aktív kölcsönzések: {active}")));
    }

    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM loans WHERE member_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let affected = sqlx::query("DELETE FROM members WHERE id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    tx.commit().await?;

    if affected == 0 {
        return Err(AppError::not_found("err_member_not_found"));
    }
    Ok(())
}

/// Olvasó adatlapja: aktív kölcsönzések, előzmények, összesítés.
pub async fn detail(pool: &SqlitePool, id: i64) -> AppResult<MemberDetail> {
    let member = get(pool, id).await?;
    let active_loans = super::loans::active_for_member(pool, id).await?;
    let history = super::loans::history_for_member(pool, id, 100).await?;
    let total_loans = super::loans::count_for_member(pool, id).await?;

    Ok(MemberDetail {
        member,
        active_loans,
        history,
        total_loans,
    })
}

/// Aktív kölcsönzések száma egy olvasónál.
pub async fn active_loan_count(pool: &SqlitePool, id: i64) -> AppResult<i64> {
    let (count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM loans WHERE member_id = ?1 AND returned_at IS NULL")
            .bind(id)
            .fetch_one(pool)
            .await?;
    Ok(count)
}

/// Olvasók exportáláshoz.
pub async fn all(pool: &SqlitePool) -> AppResult<Vec<Member>> {
    let rows = sqlx::query_as::<_, Member>(
        "SELECT id, card_number, full_name, email, phone, address, notes, is_active, created_at
         FROM members ORDER BY card_number",
    )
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
