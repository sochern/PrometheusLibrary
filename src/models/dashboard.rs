//! Irányítópult és riportok adatmodelljei.

use serde::{Deserialize, Serialize};

/// Irányítópult összesítők.
#[derive(Debug, Clone, Default, Serialize, Deserialize, sqlx::FromRow)]
pub struct DashboardStats {
    pub total_books: i64,
    pub available_books: i64,
    pub borrowed_books: i64,
    pub damaged_books: i64,
    pub lost_books: i64,
    pub archived_books: i64,
    pub active_loans: i64,
    pub overdue_loans: i64,
    pub due_soon_loans: i64,
    pub total_members: i64,
    pub active_members: i64,
    pub total_categories: i64,
}

/// Kategória szerinti megoszlás egy sora.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CategoryBreakdown {
    pub prefix: String,
    pub name_uk: String,
    pub name_hu: String,
    pub name_en: String,
    pub total: i64,
    pub available: i64,
    pub borrowed: i64,
}

/// Lejárt vagy hamarosan lejáró kölcsönzés figyelmeztetése.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DueWarning {
    pub loan_id: i64,
    pub book_id: i64,
    pub title: String,
    pub location_code: Option<String>,
    pub member_id: i64,
    pub member_name: String,
    pub card_number: String,
    pub due_date: chrono::NaiveDateTime,
    /// Napokban: negatív = lejárt, pozitív = hátralévő.
    pub days_left: i64,
}

/// Legtöbbet kölcsönzött könyvek statisztikája.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TopBook {
    pub book_id: i64,
    pub title: String,
    pub author: Option<String>,
    pub location_code: Option<String>,
    pub category_prefix: Option<String>,
    pub loan_count: i64,
}

/// Legaktívabb olvasók statisztikája.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TopMember {
    pub member_id: i64,
    pub full_name: String,
    pub card_number: String,
    pub loan_count: i64,
    pub active_count: i64,
}
