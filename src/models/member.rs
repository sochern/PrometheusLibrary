//! Olvasó (tag) modell.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

/// Egy olvasó a `members` táblából.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Member {
    pub id: i64,
    pub card_number: String,
    pub full_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub notes: Option<String>,
    pub is_active: i64,
    pub created_at: NaiveDateTime,
}

impl Member {
    pub fn is_active(&self) -> bool {
        self.is_active != 0
    }
}

/// Új olvasó – olvasójegyszám nélkül is létrehozható (automatikus generálás).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewMember {
    #[serde(default)]
    pub card_number: Option<String>,
    pub full_name: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

/// Részleges olvasó-módosítás.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemberPatch {
    #[serde(default)]
    pub card_number: Option<String>,
    #[serde(default)]
    pub full_name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

/// Olvasó adatlapja: aktív és korábbi kölcsönzésekkel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemberDetail {
    #[serde(flatten)]
    pub member: Member,
    pub active_loans: Vec<super::LoanDetail>,
    pub history: Vec<super::LoanDetail>,
    pub total_loans: i64,
}

/// Olvasójegyszám automatikus generálása (`OLV-000123` formátum).
pub fn generate_card_number(next_seq: i64) -> String {
    format!("OLV-{:06}", next_seq.max(1))
}
