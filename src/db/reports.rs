//! Riportok, statisztikák és irányítópult-lekérdezések.

use sqlx::SqlitePool;

use crate::error::AppResult;
use crate::models::{CategoryBreakdown, DashboardStats, DueWarning, TopBook, TopMember};

/// Irányítópult összesítők egyetlen lekérdezéssel.
pub async fn dashboard_stats(pool: &SqlitePool, due_soon_days: i64) -> AppResult<DashboardStats> {
    let stats = sqlx::query_as::<_, DashboardStats>(
        "SELECT
            (SELECT COUNT(*) FROM books)                                        AS total_books,
            (SELECT COUNT(*) FROM books WHERE status = 'available')             AS available_books,
            (SELECT COUNT(*) FROM books WHERE status = 'borrowed')              AS borrowed_books,
            (SELECT COUNT(*) FROM books WHERE status = 'damaged')               AS damaged_books,
            (SELECT COUNT(*) FROM books WHERE status = 'lost')                  AS lost_books,
            (SELECT COUNT(*) FROM books WHERE status = 'archived')              AS archived_books,
            (SELECT COUNT(*) FROM loans WHERE returned_at IS NULL)              AS active_loans,
            (SELECT COUNT(*) FROM loans WHERE returned_at IS NULL
                AND date(due_date) < date('now', 'localtime'))                               AS overdue_loans,
            (SELECT COUNT(*) FROM loans WHERE returned_at IS NULL
                AND date(due_date) >= date('now', 'localtime')
                AND date(due_date) <= date('now', 'localtime', '+' || ?1 || ' day'))  AS due_soon_loans,
            (SELECT COUNT(*) FROM members)                                      AS total_members,
            (SELECT COUNT(*) FROM members WHERE is_active = 1)                  AS active_members,
            (SELECT COUNT(*) FROM categories)                                   AS total_categories",
    )
    .bind(due_soon_days.clamp(1, 60))
    .fetch_one(pool)
    .await?;
    Ok(stats)
}

/// Kategória szerinti megoszlás (háromnyelvű nevekkel).
pub async fn category_breakdown(pool: &SqlitePool) -> AppResult<Vec<CategoryBreakdown>> {
    let rows = sqlx::query_as::<_, CategoryBreakdown>(
        "SELECT c.prefix, c.name_uk, c.name_hu, c.name_en,
                COUNT(b.id) AS total,
                COALESCE(SUM(CASE WHEN b.status = 'available' THEN 1 ELSE 0 END), 0) AS available,
                COALESCE(SUM(CASE WHEN b.status = 'borrowed'  THEN 1 ELSE 0 END), 0) AS borrowed
         FROM categories c
         LEFT JOIN books b ON b.category_prefix = c.prefix
         GROUP BY c.prefix
         HAVING total > 0
         ORDER BY c.sort_order, c.prefix",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Lejárt kölcsönzések figyelmeztetései.
pub async fn overdue_warnings(pool: &SqlitePool, limit: i64) -> AppResult<Vec<DueWarning>> {
    let rows = sqlx::query_as::<_, DueWarning>(
        "SELECT l.id AS loan_id, b.id AS book_id, b.title, b.location_code,
                m.id AS member_id, m.full_name AS member_name, m.card_number,
                l.due_date,
                CAST(julianday(date(l.due_date)) - julianday(date('now', 'localtime')) AS INTEGER) AS days_left
         FROM loans l
         JOIN books b ON b.id = l.book_id
         JOIN members m ON m.id = l.member_id
         WHERE l.returned_at IS NULL AND date(l.due_date) < date('now', 'localtime')
         ORDER BY l.due_date
         LIMIT ?1",
    )
    .bind(limit.clamp(1, 500))
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Hamarosan lejáró kölcsönzések figyelmeztetései.
pub async fn due_soon_warnings(
    pool: &SqlitePool,
    days: i64,
    limit: i64,
) -> AppResult<Vec<DueWarning>> {
    let rows = sqlx::query_as::<_, DueWarning>(
        "SELECT l.id AS loan_id, b.id AS book_id, b.title, b.location_code,
                m.id AS member_id, m.full_name AS member_name, m.card_number,
                l.due_date,
                CAST(julianday(date(l.due_date)) - julianday(date('now', 'localtime')) AS INTEGER) AS days_left
         FROM loans l
         JOIN books b ON b.id = l.book_id
         JOIN members m ON m.id = l.member_id
         WHERE l.returned_at IS NULL
           AND date(l.due_date) >= date('now', 'localtime')
           AND date(l.due_date) <= date('now', 'localtime', '+' || ?1 || ' day')
         ORDER BY l.due_date
         LIMIT ?2",
    )
    .bind(days.clamp(1, 60))
    .bind(limit.clamp(1, 500))
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Legtöbbet kölcsönzött könyvek.
pub async fn top_books(pool: &SqlitePool, limit: i64) -> AppResult<Vec<TopBook>> {
    let rows = sqlx::query_as::<_, TopBook>(
        "SELECT b.id AS book_id, b.title, b.author, b.location_code, b.category_prefix,
                COUNT(l.id) AS loan_count
         FROM books b
         JOIN loans l ON l.book_id = b.id
         GROUP BY b.id
         ORDER BY loan_count DESC, b.title
         LIMIT ?1",
    )
    .bind(limit.clamp(1, 100))
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Legaktívabb olvasók.
pub async fn top_members(pool: &SqlitePool, limit: i64) -> AppResult<Vec<TopMember>> {
    let rows = sqlx::query_as::<_, TopMember>(
        "SELECT m.id AS member_id, m.full_name, m.card_number,
                COUNT(l.id) AS loan_count,
                COALESCE(SUM(CASE WHEN l.returned_at IS NULL THEN 1 ELSE 0 END), 0) AS active_count
         FROM members m
         JOIN loans l ON l.member_id = m.id
         GROUP BY m.id
         ORDER BY loan_count DESC, m.full_name
         LIMIT ?1",
    )
    .bind(limit.clamp(1, 100))
    .fetch_all(pool)
    .await?;
    Ok(rows)
}
