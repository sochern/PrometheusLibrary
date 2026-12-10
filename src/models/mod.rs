//! Adatmodellek – az SQLite séma típusos megfelelői.

pub mod book;
pub mod category;
pub mod dashboard;
pub mod loan;
pub mod member;
pub mod reservation;
pub mod settings;

pub use book::{Book, BookFilter, BookLabel, BookListItem, BookPatch, BookStatus, NewBook};
pub use category::{Category, NewCategory};
pub use dashboard::{CategoryBreakdown, DashboardStats, DueWarning, TopBook, TopMember};
pub use loan::{Loan, LoanDecision, LoanDetail, LoanPolicy, LoanStatus, NewLoan};
pub use member::{Member, MemberDetail, MemberPatch, NewMember};
pub use reservation::{NewReservation, ReservationDetail, ReservationFilter};
pub use settings::{SettingKey, Settings};

use serde::{Deserialize, Serialize};

/// Lapozott lista általános burkolója.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub total_pages: i64,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, total: i64, page: i64, per_page: i64) -> Self {
        let per_page = per_page.max(1);
        let total_pages = if total == 0 {
            0
        } else {
            (total + per_page - 1) / per_page
        };
        Self {
            items,
            total,
            page,
            per_page,
            total_pages,
        }
    }
}

/// Rendezési irány.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SortDir {
    #[default]
    Asc,
    Desc,
}

impl SortDir {
    pub fn as_sql(&self) -> &'static str {
        match self {
            SortDir::Asc => "ASC",
            SortDir::Desc => "DESC",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "desc" | "descending" | "csokkeno" => SortDir::Desc,
            _ => SortDir::Asc,
        }
    }
}
