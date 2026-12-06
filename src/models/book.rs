//! Könyv modell, szűrők és státusz.

use chrono::{DateTime, NaiveDateTime};
use serde::{Deserialize, Serialize};

use super::SortDir;

/// Könyv státusza – a séma `CHECK` megszorításával egyezik.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BookStatus {
    Available,
    Borrowed,
    Damaged,
    Lost,
    Archived,
}

impl BookStatus {
    pub const ALL: [BookStatus; 5] = [
        BookStatus::Available,
        BookStatus::Borrowed,
        BookStatus::Damaged,
        BookStatus::Lost,
        BookStatus::Archived,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            BookStatus::Available => "available",
            BookStatus::Borrowed => "borrowed",
            BookStatus::Damaged => "damaged",
            BookStatus::Lost => "lost",
            BookStatus::Archived => "archived",
        }
    }

    /// i18n kulcs a megjelenített névhez.
    pub fn label_key(&self) -> &'static str {
        match self {
            BookStatus::Available => "status_available",
            BookStatus::Borrowed => "status_borrowed",
            BookStatus::Damaged => "status_damaged",
            BookStatus::Lost => "status_lost",
            BookStatus::Archived => "status_archived",
        }
    }

    /// Kölcsönözhető-e (csak a szabad példány).
    pub fn is_lendable(&self) -> bool {
        matches!(self, BookStatus::Available)
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "available" | "" => Some(BookStatus::Available),
            "borrowed" => Some(BookStatus::Borrowed),
            "damaged" => Some(BookStatus::Damaged),
            "lost" => Some(BookStatus::Lost),
            "archived" => Some(BookStatus::Archived),
            _ => None,
        }
    }
}

impl std::fmt::Display for BookStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for BookStatus {
    type Err = crate::error::AppError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        BookStatus::parse(s).ok_or_else(|| {
            crate::error::AppError::bad_request("err_invalid_status")
                .with_detail(format!("ismeretlen státusz: {s}"))
        })
    }
}

impl sqlx::Type<sqlx::Sqlite> for BookStatus {
    fn type_info() -> sqlx::sqlite::SqliteTypeInfo {
        <String as sqlx::Type<sqlx::Sqlite>>::type_info()
    }

    fn compatible(ty: &sqlx::sqlite::SqliteTypeInfo) -> bool {
        <String as sqlx::Type<sqlx::Sqlite>>::compatible(ty)
    }
}

impl<'r> sqlx::Decode<'r, sqlx::Sqlite> for BookStatus {
    fn decode(
        value: sqlx::sqlite::SqliteValueRef<'r>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync + 'static>> {
        let raw = <&str as sqlx::Decode<sqlx::Sqlite>>::decode(value)?;
        BookStatus::parse(raw).ok_or_else(|| format!("ismeretlen státusz: {raw}").into())
    }
}

impl sqlx::Encode<'_, sqlx::Sqlite> for BookStatus {
    fn encode_by_ref(
        &self,
        buf: &mut Vec<sqlx::sqlite::SqliteArgumentValue<'_>>,
    ) -> Result<sqlx::encode::IsNull, Box<dyn std::error::Error + Send + Sync + 'static>> {
        <&str as sqlx::Encode<sqlx::Sqlite>>::encode(self.as_str(), buf)
    }
}

/// Teljes könyvrekord.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Book {
    pub id: i64,
    pub legacy_id: Option<i64>,
    pub title: String,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub publish_year: Option<i64>,
    pub publish_date_raw: Option<String>,
    pub page_count: Option<i64>,
    pub illustrator: Option<String>,
    pub isbn: Option<String>,
    pub note: Option<String>,
    pub location_code: Option<String>,
    pub category_prefix: Option<String>,
    pub status: BookStatus,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// Lista-nézet: a könyv + a kategória háromnyelvű neve.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct BookListItem {
    #[sqlx(flatten)]
    pub book: Book,
    pub category_uk: Option<String>,
    pub category_hu: Option<String>,
    pub category_en: Option<String>,
    pub active_loans: i64,
}

impl BookListItem {
    pub fn category_name(&self, lang: crate::i18n::Language) -> Option<&str> {
        match lang {
            crate::i18n::Language::Hu => self.category_hu.as_deref(),
            crate::i18n::Language::Uk => self.category_uk.as_deref(),
            crate::i18n::Language::En => self.category_en.as_deref(),
        }
    }
}

/// Új könyv létrehozásához.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewBook {
    #[serde(default)]
    pub legacy_id: Option<i64>,
    pub title: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub publish_year: Option<i64>,
    #[serde(default)]
    pub publish_date_raw: Option<String>,
    #[serde(default)]
    pub page_count: Option<i64>,
    #[serde(default)]
    pub illustrator: Option<String>,
    #[serde(default)]
    pub isbn: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub location_code: Option<String>,
    #[serde(default)]
    pub category_prefix: Option<String>,
    #[serde(default)]
    pub status: Option<BookStatus>,
}

/// Részleges módosítás – csak a `Some` mezők íródnak felül.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BookPatch {
    #[serde(default)]
    pub legacy_id: Option<i64>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub publish_year: Option<i64>,
    #[serde(default)]
    pub publish_date_raw: Option<String>,
    #[serde(default)]
    pub page_count: Option<i64>,
    #[serde(default)]
    pub illustrator: Option<String>,
    #[serde(default)]
    pub isbn: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub location_code: Option<String>,
    #[serde(default)]
    pub category_prefix: Option<String>,
    #[serde(default)]
    pub status: Option<BookStatus>,
}

/// Katalógus-szűrő (keresés + szűrés + lapozás + rendezés).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookFilter {
    /// Szabad szöveges keresés (FTS5, cirill és latin, kis/nagybetű-független).
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub status: Option<BookStatus>,
    #[serde(default)]
    pub year_from: Option<i64>,
    #[serde(default)]
    pub year_to: Option<i64>,
    #[serde(default)]
    pub location_from: Option<String>,
    #[serde(default)]
    pub location_to: Option<String>,
    #[serde(default)]
    pub sort_by: Option<String>,
    #[serde(default)]
    pub sort_dir: SortDir,
    #[serde(default)]
    pub page: Option<i64>,
    #[serde(default)]
    pub per_page: Option<i64>,
}

impl Default for BookFilter {
    fn default() -> Self {
        Self {
            q: None,
            category: None,
            status: None,
            year_from: None,
            year_to: None,
            location_from: None,
            location_to: None,
            sort_by: None,
            sort_dir: SortDir::Asc,
            page: None,
            per_page: None,
        }
    }
}

impl BookFilter {
    pub fn page(&self) -> i64 {
        self.page.unwrap_or(1).max(1)
    }

    pub fn per_page(&self) -> i64 {
        self.per_page.unwrap_or(25).clamp(1, 200)
    }

    pub fn offset(&self) -> i64 {
        (self.page() - 1) * self.per_page()
    }

    /// Fehérlistázott rendezési oszlop (SQL-injekció kizárva).
    pub fn order_clause(&self) -> String {
        // A jelzetet természetes sorrendben rendezzük (`Лі 99` < `Лі 100`).
        if matches!(
            self.sort_by.as_deref().unwrap_or("location_code"),
            "location_code" | ""
        ) {
            let dir = self.sort_dir.as_sql();
            return format!(
                "b.location_code IS NULL, {}, b.id",
                crate::db::books::location_order_sql("b.location_code", dir)
            );
        }
        let column = match self.sort_by.as_deref().unwrap_or("location_code") {
            "title" => "b.title",
            "author" => "b.author",
            "publisher" => "b.publisher",
            "publish_year" => "b.publish_year",
            "page_count" => "b.page_count",
            "isbn" => "b.isbn",
            "status" => "b.status",
            "category_prefix" => "b.category_prefix",
            "legacy_id" => "b.legacy_id",
            "location_code" => "b.location_code",
            "id" => "b.id",
            "created_at" => "b.created_at",
            _ => "b.location_code",
        };
        format!(
            "{} NULLS LAST, b.id",
            format_args!("{column} {}", self.sort_dir.as_sql())
        )
    }
}

/// Nyomtatott címkéhez szükséges minimális adat.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct BookLabel {
    pub id: i64,
    pub title: String,
    pub author: Option<String>,
    pub location_code: Option<String>,
    pub category_prefix: Option<String>,
    pub isbn: Option<String>,
}

/// Formázott időbélyeg megjelenítéshez.
pub fn format_datetime(dt: &NaiveDateTime) -> String {
    let as_date: DateTime<chrono::Utc> = DateTime::from_naive_utc_and_offset(*dt, chrono::Utc);
    as_date.format("%Y-%m-%d %H:%M").to_string()
}
