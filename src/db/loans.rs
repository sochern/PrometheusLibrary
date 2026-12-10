//! Kölcsönzések adatelérése és a kölcsönzési folyamat tranzakciói.

use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use super::{books, members, now_local, reservations, settings, today_local};
use crate::error::{AppError, AppResult};
use crate::models::{BookStatus, LoanDecision, LoanDetail, LoanPolicy, LoanStatus, NewLoan};

/// Illesztett oszloplista a kölcsönzés-részletekhez.
const DETAIL_COLUMNS: &str = "l.id, l.book_id, l.member_id, l.borrowed_at, l.due_date,
    l.returned_at, l.extensions_count, l.notes,
    b.title AS book_title, b.author AS book_author, b.location_code AS location_code,
    b.category_prefix AS category_prefix,
    m.full_name AS member_name, m.card_number AS member_card";

const DETAIL_FROM: &str = " FROM loans l
    JOIN books b ON b.id = l.book_id
    JOIN members m ON m.id = l.member_id ";

/// Új kölcsönzés kiadása – teljes tranzakcióban, a kölcsönzési szabályokkal.
pub async fn issue(pool: &SqlitePool, new: &NewLoan) -> AppResult<i64> {
    let settings = settings::load(pool).await?;
    let policy = settings.loan_policy();
    // `BEGIN IMMEDIATE`: az ellenőrzés és a beszúrás között más kapcsolat ne
    // tudjon ugyanarra a példányra kölcsönzést rögzíteni.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let (member_active, member_name): (i64, String) =
        sqlx::query_as("SELECT is_active, full_name FROM members WHERE id = ?1")
            .bind(new.member_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::not_found("err_member_not_found"))?;

    // Lejárt félretartások lezárása, majd: a másnak félretett könyv nem adható ki.
    reservations::expire_holds_conn(&mut tx, settings.reservation_hold_days).await?;
    if let Some((_, holder_id, holder_name)) =
        reservations::ready_holder(&mut tx, new.book_id).await?
    {
        if holder_id != new.member_id {
            return Err(AppError::conflict("err_book_reserved").with_detail(holder_name));
        }
    }

    let (book_status_raw, book_title): (String, String) =
        sqlx::query_as("SELECT status, title FROM books WHERE id = ?1")
            .bind(new.book_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::not_found("err_book_not_found"))?;

    let (active_loans,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM loans WHERE member_id = ?1 AND returned_at IS NULL")
            .bind(new.member_id)
            .fetch_one(&mut *tx)
            .await?;

    let (book_active,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM loans WHERE book_id = ?1 AND returned_at IS NULL")
            .bind(new.book_id)
            .fetch_one(&mut *tx)
            .await?;

    let book_state = BookStatus::parse(&book_status_raw).unwrap_or(BookStatus::Available);
    let decision = policy.can_lend(
        member_active != 0,
        active_loans,
        book_state,
        book_active > 0,
    );

    if !decision.is_allowed() {
        let key = decision.error_key().unwrap_or("err_validation");
        let detail = match &decision {
            LoanDecision::TooManyLoans { active, max } => {
                format!("{member_name}: {active}/{max} aktív kölcsönzés")
            }
            LoanDecision::NotLendable { status } => format!("{book_title}: státusz = {status}"),
            _ => member_name.clone(),
        };
        return Err(AppError::bad_request(key).with_detail(detail));
    }

    let now = now_local();
    let due = policy.due_date(now, new.loan_days);

    let result = sqlx::query(
        "INSERT INTO loans (book_id, member_id, borrowed_at, due_date, extensions_count, notes)
         VALUES (?1, ?2, ?3, ?4, 0, ?5)",
    )
    .bind(new.book_id)
    .bind(new.member_id)
    .bind(now)
    .bind(due)
    .bind(
        new.notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    )
    .execute(&mut *tx)
    .await?;

    // A példány a továbbiakban kölcsönzöttnek számít.
    sqlx::query("UPDATE books SET status = 'borrowed', updated_at = datetime('now') WHERE id = ?1")
        .bind(new.book_id)
        .execute(&mut *tx)
        .await?;

    // Az olvasó erre a könyvre szóló nyitott előjegyzése ezzel teljesült.
    reservations::fulfill_for_member(&mut tx, new.book_id, new.member_id).await?;

    tx.commit().await?;
    Ok(result.last_insert_rowid())
}

/// Visszavétel: a kölcsönzés lezárása és a példány felszabadítása.
/// Visszavétel. Ha a könyvre van várakozó, az első érvényes előjegyzés félre kerül,
/// és ennek adatait adja vissza (a könyvtárosnak figyelmeztetni kell vele).
pub async fn return_loan(
    pool: &SqlitePool,
    loan_id: i64,
    note: Option<&str>,
) -> AppResult<Option<crate::models::ReservationDetail>> {
    let hold_days = settings::load(pool).await?.reservation_hold_days;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let row: Option<(i64, Option<chrono::NaiveDateTime>, String)> = sqlx::query_as(
        "SELECT l.book_id, l.returned_at, b.status FROM loans l
         JOIN books b ON b.id = l.book_id WHERE l.id = ?1",
    )
    .bind(loan_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (book_id, returned_at, book_status) =
        row.ok_or_else(|| AppError::not_found("err_loan_not_found"))?;

    if returned_at.is_some() {
        return Err(AppError::conflict("err_already_returned"));
    }

    let now = now_local();
    let note = note.map(str::trim).filter(|s| !s.is_empty());

    // A visszavételi megjegyzés a kölcsönzéskor rögzített megjegyzés mellé
    // kerül, nem írja felül azt.
    sqlx::query(
        "UPDATE loans SET returned_at = ?2,
                notes = CASE
                    WHEN ?3 IS NULL THEN notes
                    WHEN notes IS NULL OR notes = '' THEN ?3
                    ELSE notes || ' | ' || ?3
                END
         WHERE id = ?1",
    )
    .bind(loan_id)
    .bind(now)
    .bind(note)
    .execute(&mut *tx)
    .await?;

    // A példány visszakerül a polcra – kivéve, ha időközben sérültnek/elveszettnek jelölték.
    let new_status =
        if book_status == "damaged" || book_status == "lost" || book_status == "archived" {
            book_status
        } else {
            "available".to_string()
        };

    sqlx::query("UPDATE books SET status = ?2, updated_at = datetime('now') WHERE id = ?1")
        .bind(book_id)
        .bind(&new_status)
        .execute(&mut *tx)
        .await?;

    // A visszahozott, szabad könyv a várólista első érvényes tagjához kerül.
    let promoted = if new_status == "available" {
        reservations::promote_next(&mut tx, book_id, hold_days).await?
    } else {
        None
    };
    let detail = match promoted {
        Some(id) => Some(reservations::get_conn_pub(&mut tx, id).await?),
        None => None,
    };

    tx.commit().await?;
    Ok(detail)
}

/// Határidő-hosszabbítás (`+14` / `+30` nap, vagy beállítás szerinti érték).
pub async fn extend(
    pool: &SqlitePool,
    loan_id: i64,
    days: Option<i64>,
) -> AppResult<chrono::NaiveDateTime> {
    let policy: LoanPolicy = settings::load(pool).await?.loan_policy();
    let days = days.unwrap_or(policy.extension_days).clamp(1, 365);

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let row: Option<(chrono::NaiveDateTime, Option<chrono::NaiveDateTime>, i64)> =
        sqlx::query_as("SELECT due_date, returned_at, extensions_count FROM loans WHERE id = ?1")
            .bind(loan_id)
            .fetch_optional(&mut *tx)
            .await?;

    let (due_date, returned_at, extensions_count) =
        row.ok_or_else(|| AppError::not_found("err_loan_not_found"))?;

    if returned_at.is_some() {
        return Err(AppError::conflict("err_already_returned"));
    }

    let today = today_local();
    let new_due = policy.extend(due_date, today, days);

    sqlx::query("UPDATE loans SET due_date = ?2, extensions_count = ?3 WHERE id = ?1")
        .bind(loan_id)
        .bind(new_due)
        .bind(extensions_count + 1)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(new_due)
}

/// Aktív (vissza nem hozott) kölcsönzések listája, opcionális szűrűkkel.
pub async fn list_active(pool: &SqlitePool, member_id: Option<i64>) -> AppResult<Vec<LoanDetail>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT ");
    qb.push(DETAIL_COLUMNS);
    qb.push(DETAIL_FROM);
    qb.push(" WHERE l.returned_at IS NULL ");
    if let Some(id) = member_id {
        qb.push(" AND l.member_id = ").push_bind(id);
    }
    qb.push(" ORDER BY l.due_date ");
    let rows = qb.build_query_as::<LoanDetail>().fetch_all(pool).await?;
    Ok(rows)
}

/// Lejárt (határidőn túli, vissza nem hozott) kölcsönzések.
pub async fn list_overdue(pool: &SqlitePool) -> AppResult<Vec<LoanDetail>> {
    let rows = sqlx::query_as::<_, LoanDetail>(&format!(
        "SELECT {DETAIL_COLUMNS}
         {DETAIL_FROM}
         WHERE l.returned_at IS NULL AND date(l.due_date) < date('now', 'localtime')
         ORDER BY l.due_date "
    ))
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Lezárt kölcsönzések, opcionális olvasó-szűrővel.
pub async fn list_returned(
    pool: &SqlitePool,
    member_id: Option<i64>,
) -> AppResult<Vec<LoanDetail>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT ");
    qb.push(DETAIL_COLUMNS);
    qb.push(DETAIL_FROM);
    qb.push(" WHERE l.returned_at IS NOT NULL ");
    if let Some(id) = member_id {
        qb.push(" AND l.member_id = ").push_bind(id);
    }
    qb.push(" ORDER BY l.returned_at DESC LIMIT 500 ");
    let rows = qb.build_query_as::<LoanDetail>().fetch_all(pool).await?;
    Ok(rows)
}

/// Egy olvasó aktív kölcsönzései.
pub async fn active_for_member(pool: &SqlitePool, member_id: i64) -> AppResult<Vec<LoanDetail>> {
    list_active(pool, Some(member_id)).await
}

/// Egy olvasó előzményei.
pub async fn history_for_member(
    pool: &SqlitePool,
    member_id: i64,
    limit: i64,
) -> AppResult<Vec<LoanDetail>> {
    let rows = sqlx::query_as::<_, LoanDetail>(&format!(
        "SELECT {DETAIL_COLUMNS}
         {DETAIL_FROM}
         WHERE l.member_id = ?1
         ORDER BY l.borrowed_at DESC LIMIT ?2 "
    ))
    .bind(member_id)
    .bind(limit.clamp(1, 1000))
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Egy példány teljes kölcsönzési története (legújabb elöl).
pub async fn list_for_book(pool: &SqlitePool, book_id: i64) -> AppResult<Vec<LoanDetail>> {
    let rows = sqlx::query_as::<_, LoanDetail>(&format!(
        "SELECT {DETAIL_COLUMNS}
         {DETAIL_FROM}
         WHERE l.book_id = ?1
         ORDER BY l.borrowed_at DESC LIMIT 200 "
    ))
    .bind(book_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Egy olvasó összes kölcsönzésének száma.
pub async fn count_for_member(pool: &SqlitePool, member_id: i64) -> AppResult<i64> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM loans WHERE member_id = ?1")
        .bind(member_id)
        .fetch_one(pool)
        .await?;
    Ok(count)
}

/// Egy könyvhöz tartozó aktív kölcsönzés (ha van).
pub async fn active_for_book(pool: &SqlitePool, book_id: i64) -> AppResult<Option<LoanDetail>> {
    let row = sqlx::query_as::<_, LoanDetail>(&format!(
        "SELECT {DETAIL_COLUMNS}
         {DETAIL_FROM}
         WHERE l.book_id = ?1 AND l.returned_at IS NULL
         ORDER BY l.borrowed_at DESC LIMIT 1 "
    ))
    .bind(book_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Egy kölcsönzés részletei.
pub async fn get(pool: &SqlitePool, loan_id: i64) -> AppResult<LoanDetail> {
    sqlx::query_as::<_, LoanDetail>(&format!(
        "SELECT {DETAIL_COLUMNS} {DETAIL_FROM} WHERE l.id = ?1"
    ))
    .bind(loan_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::not_found("err_loan_not_found"))
}

/// Minden kölcsönzés exportáláshoz.
pub async fn all(pool: &SqlitePool) -> AppResult<Vec<LoanDetail>> {
    let rows = sqlx::query_as::<_, LoanDetail>(&format!(
        "SELECT {DETAIL_COLUMNS} {DETAIL_FROM} ORDER BY l.borrowed_at DESC"
    ))
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Aktuális státusz kiszámítása a megadott mai napra.
pub fn status_of(loan: &LoanDetail, today: chrono::NaiveDate) -> LoanStatus {
    loan.status(today)
}

/// Ellenőrzi, hogy az olvasó kölcsönözhet-e (a tranzakció megnyitása nélkül).
pub async fn check_lendable(
    pool: &SqlitePool,
    book_id: i64,
    member_id: i64,
) -> AppResult<LoanDecision> {
    let policy = settings::load(pool).await?.loan_policy();
    let member = members::get(pool, member_id).await?;
    let book = books::get(pool, book_id).await?;
    let active_loans = members::active_loan_count(pool, member_id).await?;
    let book_active = active_for_book(pool, book_id).await?.is_some();

    Ok(policy.can_lend(member.is_active(), active_loans, book.status, book_active))
}
