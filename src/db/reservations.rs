//! Foglalások / várólista.
//!
//! Működés röviden:
//! * Előjegyzés csak kikölcsönzött (vagy már másnak félretett) könyvre vehető fel.
//! * A várólista sorrendje a felvétel sorrendje (FIFO).
//! * Visszavételkor az első érvényes várakozó `ready` állapotba kerül: a könyv
//!   `hold_until`-ig félre van téve neki. A könyv státusza ilyenkor `available`
//!   marad (a `books` tábla szerkezete nem változott), a félretartást a
//!   kölcsönzés ellenőrzi.
//! * A félretartott könyvet más olvasónak nem lehet kiadni; az előjegyzőnek
//!   kiadva a foglalás `fulfilled` lesz.
//! * Ha a félretartás lejár, a foglalás `expired`, és a következő várakozó lép elő.

use sqlx::{SqliteConnection, SqlitePool};

use super::{now_local, settings, today_local};
use crate::error::{AppError, AppResult};
use crate::models::reservation::status;
use crate::models::{NewReservation, ReservationDetail, ReservationFilter};

const DETAIL_SELECT: &str = "SELECT r.id, r.book_id, r.member_id, r.status, r.created_at,
        r.notified_at, r.hold_until, r.closed_at, r.notes,
        b.title AS book_title, b.author AS book_author, b.location_code AS location_code,
        m.full_name AS member_name, m.card_number AS member_card,
        m.phone AS member_phone, m.email AS member_email,
        CASE WHEN r.status = 'waiting'
             THEN (SELECT COUNT(*) FROM reservations r2
                   WHERE r2.book_id = r.book_id AND r2.status = 'waiting' AND r2.id <= r.id)
             ELSE 0 END AS queue_position
     FROM reservations r
     JOIN books b ON b.id = r.book_id
     JOIN members m ON m.id = r.member_id ";

fn not_found() -> AppError {
    AppError::not_found("err_not_found")
}

pub async fn get(pool: &SqlitePool, id: i64) -> AppResult<ReservationDetail> {
    sqlx::query_as::<_, ReservationDetail>(&format!("{DETAIL_SELECT} WHERE r.id = ?1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(not_found)
}

async fn get_conn(conn: &mut SqliteConnection, id: i64) -> AppResult<ReservationDetail> {
    sqlx::query_as::<_, ReservationDetail>(&format!("{DETAIL_SELECT} WHERE r.id = ?1"))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(not_found)
}

pub(crate) async fn get_conn_pub(
    conn: &mut SqliteConnection,
    id: i64,
) -> AppResult<ReservationDetail> {
    get_conn(conn, id).await
}

/// Foglalások listája. A lejárt félretartásokat előtte lezárja.
pub async fn list(
    pool: &SqlitePool,
    filter: &ReservationFilter,
) -> AppResult<Vec<ReservationDetail>> {
    expire_holds(pool).await?;

    let mut sql = format!("{DETAIL_SELECT} WHERE 1=1 ");
    match filter.state.as_deref().unwrap_or("open") {
        "waiting" => sql.push_str(" AND r.status = 'waiting' "),
        "ready" => sql.push_str(" AND r.status = 'ready' "),
        "closed" => sql.push_str(" AND r.status IN ('fulfilled', 'cancelled', 'expired') "),
        "all" => {}
        _ => sql.push_str(" AND r.status IN ('waiting', 'ready') "),
    }
    // A paraméterek számozása a ténylegesen használt szűrőkhöz igazodik.
    let mut index = 0;
    if filter.book_id.is_some() {
        index += 1;
        sql.push_str(&format!(" AND r.book_id = ?{index} "));
    }
    if filter.member_id.is_some() {
        index += 1;
        sql.push_str(&format!(" AND r.member_id = ?{index} "));
    }
    sql.push_str(
        " ORDER BY CASE r.status WHEN 'ready' THEN 0 WHEN 'waiting' THEN 1 ELSE 2 END,
                   CASE WHEN r.status IN ('waiting', 'ready') THEN r.hold_until END,
                   CASE WHEN r.status IN ('waiting', 'ready') THEN r.id END,
                   r.closed_at DESC
          LIMIT 500",
    );

    let mut query = sqlx::query_as::<_, ReservationDetail>(&sql);
    if let Some(book_id) = filter.book_id {
        query = query.bind(book_id);
    }
    if let Some(member_id) = filter.member_id {
        query = query.bind(member_id);
    }
    Ok(query.fetch_all(pool).await?)
}

/// A könyvhöz jelenleg félretett foglalás (ha van): `(foglalás, olvasó, olvasó neve)`.
pub(crate) async fn ready_holder(
    conn: &mut SqliteConnection,
    book_id: i64,
) -> AppResult<Option<(i64, i64, String)>> {
    let row = sqlx::query_as::<_, (i64, i64, String)>(
        "SELECT r.id, r.member_id, m.full_name FROM reservations r
         JOIN members m ON m.id = r.member_id
         WHERE r.book_id = ?1 AND r.status = 'ready'",
    )
    .bind(book_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row)
}

/// Új foglalás felvétele.
pub async fn create(pool: &SqlitePool, new: &NewReservation) -> AppResult<i64> {
    let settings = settings::load(pool).await?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    expire_holds_conn(&mut tx, settings.reservation_hold_days).await?;

    let (member_active, member_name): (i64, String) =
        sqlx::query_as("SELECT is_active, full_name FROM members WHERE id = ?1")
            .bind(new.member_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::not_found("err_member_not_found"))?;
    if member_active == 0 {
        return Err(AppError::bad_request("err_member_inactive").with_detail(member_name));
    }

    let (book_status, book_title): (String, String) =
        sqlx::query_as("SELECT status, title FROM books WHERE id = ?1")
            .bind(new.book_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::not_found("err_book_not_found"))?;

    let (book_out,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM loans WHERE book_id = ?1 AND returned_at IS NULL")
            .bind(new.book_id)
            .fetch_one(&mut *tx)
            .await?;
    let holder = ready_holder(&mut tx, new.book_id).await?;

    // Előjegyezni csak kint lévő (vagy már másnak félretett) könyvet lehet; a
    // szabad példányt egyszerűen ki kell adni, a selejtezett/elveszett nem kérhető.
    let reservable = matches!(book_status.as_str(), "available" | "borrowed")
        && (book_out > 0 || book_status == "borrowed" || holder.is_some());
    if !reservable {
        return Err(AppError::bad_request("err_book_not_reservable").with_detail(book_title));
    }

    // Aki éppen nála tart egy példányt, ne jegyezze elő saját magának.
    let (has_it,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM loans WHERE book_id = ?1 AND member_id = ?2 AND returned_at IS NULL",
    )
    .bind(new.book_id)
    .bind(new.member_id)
    .fetch_one(&mut *tx)
    .await?;
    if has_it > 0 {
        return Err(
            AppError::bad_request("err_already_borrowed_by_member").with_detail(member_name)
        );
    }

    let (duplicate,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM reservations
         WHERE book_id = ?1 AND member_id = ?2 AND status IN ('waiting', 'ready')",
    )
    .bind(new.book_id)
    .bind(new.member_id)
    .fetch_one(&mut *tx)
    .await?;
    if duplicate > 0 {
        return Err(AppError::conflict("err_reservation_duplicate").with_detail(member_name));
    }

    let (open,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM reservations WHERE member_id = ?1 AND status IN ('waiting', 'ready')",
    )
    .bind(new.member_id)
    .fetch_one(&mut *tx)
    .await?;
    if open >= settings.max_reservations_per_member {
        return Err(
            AppError::bad_request("err_reservation_limit").with_detail(format!(
                "{member_name}: {open}/{}",
                settings.max_reservations_per_member
            )),
        );
    }

    let notes = new
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let result = sqlx::query(
        "INSERT INTO reservations (book_id, member_id, status, created_at, notes)
         VALUES (?1, ?2, 'waiting', ?3, ?4)",
    )
    .bind(new.book_id)
    .bind(new.member_id)
    .bind(now_local())
    .bind(notes)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(result.last_insert_rowid())
}

/// Foglalás lemondása. Ha a félretett foglalást mondják le, a következő
/// várakozó lép elő; ennek adatait adja vissza.
pub async fn cancel(pool: &SqlitePool, id: i64) -> AppResult<Option<ReservationDetail>> {
    let hold_days = settings::load(pool).await?.reservation_hold_days;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let (book_id, current): (i64, String) =
        sqlx::query_as("SELECT book_id, status FROM reservations WHERE id = ?1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(not_found)?;
    if current != status::WAITING && current != status::READY {
        return Err(AppError::conflict("err_reservation_closed"));
    }

    sqlx::query("UPDATE reservations SET status = 'cancelled', closed_at = ?2 WHERE id = ?1")
        .bind(id)
        .bind(now_local())
        .execute(&mut *tx)
        .await?;

    let promoted = if current == status::READY {
        match promote_next(&mut tx, book_id, hold_days).await? {
            Some(next) => Some(get_conn(&mut tx, next).await?),
            None => None,
        }
    } else {
        None
    };

    tx.commit().await?;
    Ok(promoted)
}

/// A következő érvényes várakozót félreteszi (`ready`), ha a könyv szabad és nincs
/// már félretett foglalása. Inaktív olvasók várakozó foglalásait lemondja.
/// Visszaadja az előléptetett foglalás azonosítóját.
pub(crate) async fn promote_next(
    conn: &mut SqliteConnection,
    book_id: i64,
    hold_days: i64,
) -> AppResult<Option<i64>> {
    let (book_status,): (String,) = sqlx::query_as("SELECT status FROM books WHERE id = ?1")
        .bind(book_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::not_found("err_book_not_found"))?;
    let (out,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM loans WHERE book_id = ?1 AND returned_at IS NULL")
            .bind(book_id)
            .fetch_one(&mut *conn)
            .await?;
    if book_status != "available" || out > 0 || ready_holder(conn, book_id).await?.is_some() {
        return Ok(None);
    }

    let now = now_local();
    let hold_until = today_local() + chrono::Duration::days(hold_days.clamp(1, 60));

    loop {
        let next: Option<(i64, i64)> = sqlx::query_as(
            "SELECT r.id, m.is_active FROM reservations r
             JOIN members m ON m.id = r.member_id
             WHERE r.book_id = ?1 AND r.status = 'waiting'
             ORDER BY r.id LIMIT 1",
        )
        .bind(book_id)
        .fetch_optional(&mut *conn)
        .await?;

        let Some((reservation_id, active)) = next else {
            return Ok(None);
        };

        if active == 0 {
            sqlx::query(
                "UPDATE reservations SET status = 'cancelled', closed_at = ?2 WHERE id = ?1",
            )
            .bind(reservation_id)
            .bind(now)
            .execute(&mut *conn)
            .await?;
            continue;
        }

        sqlx::query(
            "UPDATE reservations SET status = 'ready', notified_at = ?2, hold_until = ?3
             WHERE id = ?1",
        )
        .bind(reservation_id)
        .bind(now)
        .bind(hold_until)
        .execute(&mut *conn)
        .await?;
        return Ok(Some(reservation_id));
    }
}

/// Egy olvasó nyitott foglalásainak lezárása egy könyvre (kiadáskor: teljesült).
pub(crate) async fn fulfill_for_member(
    conn: &mut SqliteConnection,
    book_id: i64,
    member_id: i64,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE reservations SET status = 'fulfilled', closed_at = ?3
         WHERE book_id = ?1 AND member_id = ?2 AND status IN ('waiting', 'ready')",
    )
    .bind(book_id)
    .bind(member_id)
    .bind(now_local())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Lejárt félretartások lezárása és a következő várakozók előléptetése.
/// Visszaadja a lejárt foglalások számát.
pub(crate) async fn expire_holds_conn(
    conn: &mut SqliteConnection,
    hold_days: i64,
) -> AppResult<usize> {
    let expired: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT id, book_id FROM reservations WHERE status = 'ready' AND hold_until < ?1",
    )
    .bind(today_local())
    .fetch_all(&mut *conn)
    .await?;

    for (id, book_id) in &expired {
        sqlx::query("UPDATE reservations SET status = 'expired', closed_at = ?2 WHERE id = ?1")
            .bind(id)
            .bind(now_local())
            .execute(&mut *conn)
            .await?;
        promote_next(conn, *book_id, hold_days).await?;
    }
    Ok(expired.len())
}

/// Lejárt félretartások kezelése. Ha nincs lejárt foglalás, nem foglalja le az írási zárat.
pub async fn expire_holds(pool: &SqlitePool) -> AppResult<usize> {
    let (due,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM reservations WHERE status = 'ready' AND hold_until < ?1",
    )
    .bind(today_local())
    .fetch_one(pool)
    .await?;
    if due == 0 {
        return Ok(0);
    }
    let hold_days = settings::load(pool).await?.reservation_hold_days;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let n = expire_holds_conn(&mut tx, hold_days).await?;
    tx.commit().await?;
    Ok(n)
}

/// Ha egy könyv kézi státuszváltással lett újra szabad, a várólista éléről
/// gondoskodik (ugyanúgy, mintha visszavették volna).
pub async fn promote_if_available(pool: &SqlitePool, book_id: i64) -> AppResult<()> {
    let hold_days = settings::load(pool).await?.reservation_hold_days;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    promote_next(&mut tx, book_id, hold_days).await?;
    tx.commit().await?;
    Ok(())
}

/// Háttérfeladat: 10 percenként lezárja a lejárt félretartásokat, így a várólista
/// akkor is halad, ha senki nem nyit meg egy foglalás-nézetet.
pub fn spawn_housekeeping(pool: SqlitePool) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(600)).await;
            match expire_holds(&pool).await {
                Ok(0) => {}
                Ok(n) => tracing::info!(count = n, "lejárt foglalások lezárva"),
                Err(e) => tracing::warn!(error = %e, "a foglalások karbantartása nem sikerült"),
            }
        }
    });
}
