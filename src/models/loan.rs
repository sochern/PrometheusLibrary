//! Kölcsönzés modell és üzleti szabályai.

use chrono::{Duration, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

/// A kölcsönzés állapota (számított mező, nem tárolt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoanStatus {
    /// Aktív, még nem járt le.
    Active,
    /// Aktív, de a határidő lejárt.
    Overdue,
    /// Visszahozták.
    Returned,
}

impl LoanStatus {
    pub fn label_key(&self) -> &'static str {
        match self {
            LoanStatus::Active => "loan_active",
            LoanStatus::Overdue => "loan_overdue",
            LoanStatus::Returned => "loan_returned",
        }
    }
}

/// Kölcsönzés rekord.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Loan {
    pub id: i64,
    pub book_id: i64,
    pub member_id: i64,
    pub borrowed_at: NaiveDateTime,
    pub due_date: NaiveDateTime,
    pub returned_at: Option<NaiveDateTime>,
    pub extensions_count: i64,
    pub notes: Option<String>,
}

impl Loan {
    pub fn status(&self, today: NaiveDate) -> LoanStatus {
        if self.returned_at.is_some() {
            LoanStatus::Returned
        } else if self.due_date.date() < today {
            LoanStatus::Overdue
        } else {
            LoanStatus::Active
        }
    }

    pub fn is_active(&self) -> bool {
        self.returned_at.is_none()
    }
}

/// Kölcsönzés részletekkel (könyv + olvasó adatai).
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LoanDetail {
    pub id: i64,
    pub book_id: i64,
    pub member_id: i64,
    pub borrowed_at: NaiveDateTime,
    pub due_date: NaiveDateTime,
    pub returned_at: Option<NaiveDateTime>,
    pub extensions_count: i64,
    pub notes: Option<String>,
    pub book_title: String,
    pub book_author: Option<String>,
    pub location_code: Option<String>,
    pub category_prefix: Option<String>,
    pub member_name: String,
    pub member_card: String,
}

impl LoanDetail {
    pub fn status(&self, today: NaiveDate) -> LoanStatus {
        if self.returned_at.is_some() {
            LoanStatus::Returned
        } else if self.due_date.date() < today {
            LoanStatus::Overdue
        } else {
            LoanStatus::Active
        }
    }

    /// Késedelmi napok száma (0, ha nincs késés vagy már visszahozták).
    pub fn overdue_days(&self, today: NaiveDate) -> i64 {
        match self.status(today) {
            LoanStatus::Overdue => (today - self.due_date.date()).num_days().max(0),
            _ => 0,
        }
    }

    /// Hátralévő napok (negatív, ha lejárt).
    pub fn days_remaining(&self, today: NaiveDate) -> i64 {
        (self.due_date.date() - today).num_days()
    }
}

/// Új kölcsönzés kéréséhez.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewLoan {
    pub book_id: i64,
    pub member_id: i64,
    #[serde(default)]
    pub loan_days: Option<i64>,
    #[serde(default)]
    pub notes: Option<String>,
}

/// Kölcsönzési szabályok – unit tesztekkel fedve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoanPolicy {
    pub max_loans_per_member: i64,
    pub loan_period_days: i64,
    pub extension_days: i64,
}

impl Default for LoanPolicy {
    fn default() -> Self {
        Self {
            max_loans_per_member: 5,
            loan_period_days: 30,
            extension_days: 14,
        }
    }
}

/// A kölcsönzés engedélyezésének döntése.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoanDecision {
    Allowed,
    /// Az olvasó nem aktív.
    MemberInactive,
    /// Az olvasónak már túl sok könyve van.
    TooManyLoans {
        active: i64,
        max: i64,
    },
    /// A példány nem kölcsönözhető (státusz vagy már kikölcsönözték).
    NotLendable {
        status: &'static str,
    },
}

impl LoanDecision {
    pub fn is_allowed(&self) -> bool {
        matches!(self, LoanDecision::Allowed)
    }

    /// i18n kulcs a felhasználói hibaüzenethez.
    pub fn error_key(&self) -> Option<&'static str> {
        match self {
            LoanDecision::Allowed => None,
            LoanDecision::MemberInactive => Some("err_member_inactive"),
            LoanDecision::TooManyLoans { .. } => Some("err_loan_limit"),
            LoanDecision::NotLendable { .. } => Some("err_not_lendable"),
        }
    }
}

impl LoanPolicy {
    /// Új kölcsönzés kiadásának engedélyezése.
    pub fn can_lend(
        &self,
        member_active: bool,
        member_active_loans: i64,
        book_status: super::BookStatus,
        book_has_active_loan: bool,
    ) -> LoanDecision {
        if !member_active {
            return LoanDecision::MemberInactive;
        }
        if member_active_loans >= self.max_loans_per_member {
            return LoanDecision::TooManyLoans {
                active: member_active_loans,
                max: self.max_loans_per_member,
            };
        }
        if book_has_active_loan || !book_status.is_lendable() {
            return LoanDecision::NotLendable {
                status: book_status.as_str(),
            };
        }
        LoanDecision::Allowed
    }

    /// Határidő számítása a kiadás napjától.
    pub fn due_date(&self, from: NaiveDateTime, custom_days: Option<i64>) -> NaiveDateTime {
        let days = custom_days.unwrap_or(self.loan_period_days).clamp(1, 365);
        from + Duration::days(days)
    }

    /// Hosszabbítás: a határidőtől vagy a mai naptól számítva.
    pub fn extend(&self, due_date: NaiveDateTime, today: NaiveDate, days: i64) -> NaiveDateTime {
        let base = if due_date.date() < today {
            today
        } else {
            due_date.date()
        };
        base.and_time(due_date.time()) + Duration::days(days)
    }
}
