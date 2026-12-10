//! Foglalások (előjegyzések) modellje.

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

/// Egy foglalás állapotai (a `reservations.status` oszlop értékei).
pub mod status {
    pub const WAITING: &str = "waiting";
    pub const READY: &str = "ready";
    pub const FULFILLED: &str = "fulfilled";
    pub const CANCELLED: &str = "cancelled";
    pub const EXPIRED: &str = "expired";
}

/// Új foglalás felvétele.
#[derive(Debug, Clone, Deserialize)]
pub struct NewReservation {
    pub book_id: i64,
    pub member_id: i64,
    #[serde(default)]
    pub notes: Option<String>,
}

/// Foglalás a könyv és az olvasó adataival együtt.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ReservationDetail {
    pub id: i64,
    pub book_id: i64,
    pub member_id: i64,
    pub status: String,
    pub created_at: NaiveDateTime,
    pub notified_at: Option<NaiveDateTime>,
    pub hold_until: Option<NaiveDate>,
    pub closed_at: Option<NaiveDateTime>,
    pub notes: Option<String>,
    pub book_title: String,
    pub book_author: Option<String>,
    pub location_code: Option<String>,
    pub member_name: String,
    pub member_card: String,
    pub member_phone: Option<String>,
    pub member_email: Option<String>,
    /// Sorszám a várólistán (1 = következő); félretett/lezárt foglalásnál 0.
    pub queue_position: i64,
}

/// Lista-szűrő.
#[derive(Debug, Clone, Default)]
pub struct ReservationFilter {
    /// `open` (alapértelmezés: waiting + ready), `waiting`, `ready`, `closed`, `all`.
    pub state: Option<String>,
    pub book_id: Option<i64>,
    pub member_id: Option<i64>,
}
