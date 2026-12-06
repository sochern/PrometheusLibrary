//! CSV export – UTF-8 BOM-mal (Excel-barát), minden lista három nyelven is
//! értelmezhető fejléccel exportálható.

use serde::Serialize;

use crate::error::AppResult;
use crate::i18n::{t, Language};
use crate::models::{Book, LoanDetail, Member};

/// Az export típusa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// Teljes vagy szűrt könyvkatalógus.
    Books,
    /// Kölcsönzések listája.
    Loans,
    /// Olvasók listája.
    Members,
}

impl ExportFormat {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "books" | "catalog" | "katalogus" => Some(ExportFormat::Books),
            "loans" | "circulation" | "kolcsonzes" => Some(ExportFormat::Loans),
            "members" | "olvasok" => Some(ExportFormat::Members),
            _ => None,
        }
    }

    /// i18n kulcs a felületi gombhoz.
    pub fn label_key(&self) -> &'static str {
        match self {
            ExportFormat::Books => "export_catalog",
            ExportFormat::Loans => "export_loans",
            ExportFormat::Members => "export_members",
        }
    }
}

/// CSV exportáló: BOM-ot és megfelelő idézőjelezést biztosít.
pub struct CsvExporter {
    buffer: Vec<u8>,
}

impl Default for CsvExporter {
    fn default() -> Self {
        Self::new()
    }
}

impl CsvExporter {
    /// Új exportáló UTF-8 BOM-mal (Excel-barát).
    pub fn new() -> Self {
        Self {
            buffer: vec![0xEF, 0xBB, 0xBF],
        }
    }

    /// Sor hozzáfűzése – az értékek idézőjelbe kerülnek, ha szükséges.
    pub fn push_record<I, S>(&mut self, values: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let line = values
            .into_iter()
            .map(|v| escape_field(v.as_ref()))
            .collect::<Vec<_>>()
            .join(",");
        self.buffer.extend_from_slice(line.as_bytes());
        self.buffer.extend_from_slice(b"\r\n");
    }

    /// Kész CSV bájtok.
    pub fn into_bytes(self) -> Vec<u8> {
        self.buffer
    }

    /// Kész CSV szöveg (a BOM megtartásával).
    pub fn into_string(self) -> String {
        String::from_utf8_lossy(&self.buffer).into_owned()
    }
}

/// Táblázatkezelő-képlet (CSV-injekció) semlegesítése.
///
/// Az Excel/LibreOffice a `=`, `+`, `@` (és szóköz nélküli `-`) karakterrel
/// kezdődő cellát képletként értelmezi, így egy `=HYPERLINK(...)` című könyv
/// vagy olvasónév az exportált fájl megnyitásakor kódot futtathatna. Az ilyen
/// mezők elé aposztróf kerül; a `-` után számjegy (negatív szám, ISBN) marad.
fn neutralize_formula(value: &str) -> std::borrow::Cow<'_, str> {
    let mut chars = value.chars();
    let dangerous = match chars.next() {
        Some('=') | Some('+') | Some('@') | Some('\t') | Some('\r') => true,
        Some('-') => !matches!(chars.next(), Some(c) if c.is_ascii_digit()),
        _ => false,
    };
    if dangerous {
        std::borrow::Cow::Owned(format!("'{value}"))
    } else {
        std::borrow::Cow::Borrowed(value)
    }
}

/// CSV mező escape-elése (RFC 4180), képlet-semlegesítéssel.
pub fn escape_field(value: &str) -> String {
    let value = neutralize_formula(value);
    let value = value.as_ref();
    let needs_quotes = value.contains(',')
        || value.contains('"')
        || value.contains('\n')
        || value.contains('\r')
        || value.starts_with(' ')
        || value.ends_with(' ');

    if needs_quotes {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// Könyvek exportálása a kért nyelven.
pub fn export_books(books: &[Book], lang: Language) -> Vec<u8> {
    let mut exporter = CsvExporter::new();
    exporter.push_record([
        t(lang, "id"),
        t(lang, "legacy_id"),
        t(lang, "title"),
        t(lang, "author"),
        t(lang, "publisher"),
        t(lang, "publish_year"),
        t(lang, "page_count"),
        t(lang, "illustrator"),
        t(lang, "isbn"),
        t(lang, "note"),
        t(lang, "location_code"),
        t(lang, "category"),
        t(lang, "status"),
        t(lang, "created_at"),
        t(lang, "updated_at"),
    ]);

    for book in books {
        exporter.push_record([
            book.id.to_string(),
            opt(book.legacy_id.map(|v| v.to_string())),
            book.title.clone(),
            opt(book.author.clone()),
            opt(book.publisher.clone()),
            opt(book.publish_year.map(|v| v.to_string())),
            opt(book.page_count.map(|v| v.to_string())),
            opt(book.illustrator.clone()),
            opt(book.isbn.clone()),
            opt(book.note.clone()),
            opt(book.location_code.clone()),
            opt(book.category_prefix.clone()),
            book.status.as_str().to_string(),
            book.created_at.to_string(),
            book.updated_at.to_string(),
        ]);
    }

    exporter.into_bytes()
}

/// Kölcsönzések exportálása.
pub fn export_loans(loans: &[LoanDetail], lang: Language) -> Vec<u8> {
    let mut exporter = CsvExporter::new();
    exporter.push_record([
        t(lang, "id"),
        t(lang, "book"),
        t(lang, "author"),
        t(lang, "location_code"),
        t(lang, "member"),
        t(lang, "card_number"),
        t(lang, "borrowed_at"),
        t(lang, "due_date"),
        t(lang, "returned_at"),
        t(lang, "extensions_count"),
        t(lang, "status"),
        t(lang, "notes"),
    ]);

    let today = chrono::Utc::now().naive_utc().date();

    for loan in loans {
        exporter.push_record([
            loan.id.to_string(),
            loan.book_title.clone(),
            opt(loan.book_author.clone()),
            opt(loan.location_code.clone()),
            loan.member_name.clone(),
            loan.member_card.clone(),
            loan.borrowed_at.to_string(),
            loan.due_date.to_string(),
            opt(loan.returned_at.map(|v| v.to_string())),
            loan.extensions_count.to_string(),
            t(lang, loan.status(today).label_key()).to_string(),
            opt(loan.notes.clone()),
        ]);
    }

    exporter.into_bytes()
}

/// Olvasók exportálása.
pub fn export_members(members: &[Member], lang: Language) -> Vec<u8> {
    let mut exporter = CsvExporter::new();
    exporter.push_record([
        t(lang, "id"),
        t(lang, "card_number"),
        t(lang, "full_name"),
        t(lang, "email"),
        t(lang, "phone"),
        t(lang, "address"),
        t(lang, "notes"),
        t(lang, "is_active"),
        t(lang, "member_since"),
    ]);

    for member in members {
        exporter.push_record([
            member.id.to_string(),
            member.card_number.clone(),
            member.full_name.clone(),
            opt(member.email.clone()),
            opt(member.phone.clone()),
            opt(member.address.clone()),
            opt(member.notes.clone()),
            if member.is_active() {
                t(lang, "yes").to_string()
            } else {
                t(lang, "no").to_string()
            },
            member.created_at.to_string(),
        ]);
    }

    exporter.into_bytes()
}

/// `Option<String>` → `String` (üres, ha nincs érték).
fn opt(value: Option<String>) -> String {
    value.unwrap_or_default()
}

/// Leltárív exportálása (könyvek, a nyomtatási nézethez használt oszlopokkal).
pub fn export_inventory_books(books: &[Book], lang: Language) -> AppResult<Vec<u8>> {
    let mut exporter = CsvExporter::new();
    exporter.push_record([
        t(lang, "sheet_number"),
        t(lang, "location_code"),
        t(lang, "title"),
        t(lang, "author"),
        t(lang, "publish_year"),
        t(lang, "isbn"),
        t(lang, "status"),
        t(lang, "note"),
    ]);

    for (index, book) in books.iter().enumerate() {
        exporter.push_record([
            (index + 1).to_string(),
            opt(book.location_code.clone()),
            book.title.clone(),
            opt(book.author.clone()),
            opt(book.publish_year.map(|v| v.to_string())),
            opt(book.isbn.clone()),
            book.status.as_str().to_string(),
            opt(book.note.clone()),
        ]);
    }

    Ok(exporter.into_bytes())
}

/// Sorok általános exportja (a `#[derive(Serialize)]` típusokhoz).
pub fn export_serialized<T: Serialize>(rows: &[T]) -> AppResult<Vec<u8>> {
    let mut writer = csv::WriterBuilder::new()
        .has_headers(true)
        .from_writer(vec![0xEF, 0xBB, 0xBF]);

    for row in rows {
        writer
            .serialize(row)
            .map_err(|e| crate::error::AppError::Internal(format!("CSV export hiba: {e}")))?;
    }

    writer
        .into_inner()
        .map_err(|e| crate::error::AppError::Internal(format!("CSV export hiba: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BookStatus, Category};

    fn book() -> Book {
        Book {
            id: 1,
            legacy_id: Some(1),
            title: "Кобзар, вибрані твори".to_string(),
            author: Some("Шевченко Т.Г.".to_string()),
            publisher: Some("Київ \"Дніпро\"".to_string()),
            publish_year: Some(1989),
            publish_date_raw: Some("1989".to_string()),
            page_count: Some(540),
            illustrator: None,
            isbn: Some("5-308-00287-8".to_string()),
            note: None,
            location_code: Some("Лі 201".to_string()),
            category_prefix: Some("Лі".to_string()),
            status: BookStatus::Available,
            created_at: chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
            updated_at: chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
        }
    }

    #[test]
    fn escape_field_neutralizes_spreadsheet_formulas() {
        assert_eq!(escape_field("=1+1"), "'=1+1");
        assert_eq!(escape_field("@SUM(A1)"), "'@SUM(A1)");
        assert_eq!(escape_field("+36 30 123"), "'+36 30 123");
        assert_eq!(escape_field("- szöveg"), "'- szöveg");
        // Negatív szám és ISBN-kötőjel változatlan marad.
        assert_eq!(escape_field("-5"), "-5");
        assert_eq!(escape_field("978-966-03"), "978-966-03");
    }

    #[test]
    fn exporter_starts_with_utf8_bom() {
        let bytes = export_books(&[book()], Language::Hu);
        assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
    }

    #[test]
    fn escape_field_quotes_when_needed() {
        assert_eq!(escape_field("Кобзар"), "Кобзар");
        assert_eq!(escape_field("a,b"), "\"a,b\"");
        assert_eq!(escape_field("Київ \"Дніпро\""), "\"Київ \"\"Дніпро\"\"\"");
        assert_eq!(escape_field("sor\núj"), "\"sor\núj\"");
    }

    #[test]
    fn export_books_contains_header_and_row_in_requested_language() {
        let hu = String::from_utf8(export_books(&[book()], Language::Hu)).expect("utf8");
        assert!(hu.contains("Cím"));
        assert!(hu.contains("Jelzet"));

        let en = String::from_utf8(export_books(&[book()], Language::En)).expect("utf8");
        assert!(en.contains("Title"));
        assert!(en.contains("Shelf mark"));

        let uk = String::from_utf8(export_books(&[book()], Language::Uk)).expect("utf8");
        assert!(uk.contains("Назва"));
        assert!(uk.contains("Шифр"));
    }

    #[test]
    fn export_books_roundtrips_through_csv_reader() {
        let bytes = export_books(&[book()], Language::En);
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(true)
            .from_reader(&bytes[3..]);

        let headers = reader.headers().expect("fejléc").clone();
        assert_eq!(headers.get(2), Some("Title"));

        let record = reader.records().next().expect("sor").expect("olvasható");
        assert_eq!(record.get(2), Some("Кобзар, вибрані твори"));
        assert_eq!(record.get(4), Some("Київ \"Дніпро\""));
        assert_eq!(record.get(10), Some("Лі 201"));
    }

    #[test]
    fn export_members_marks_active_status_in_all_languages() {
        let member = Member {
            id: 1,
            card_number: "OLV-000001".to_string(),
            full_name: "Шевченко Тарас".to_string(),
            email: None,
            phone: None,
            address: None,
            notes: None,
            is_active: 1,
            created_at: chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
        };

        let hu =
            String::from_utf8(export_members(std::slice::from_ref(&member), Language::Hu)).unwrap();
        assert!(hu.contains("Igen"));
        let en = String::from_utf8(export_members(&[member], Language::En)).unwrap();
        assert!(en.contains("Yes"));
    }

    #[test]
    fn export_format_parses_aliases() {
        assert_eq!(ExportFormat::parse("books"), Some(ExportFormat::Books));
        assert_eq!(ExportFormat::parse("LOANS"), Some(ExportFormat::Loans));
        assert_eq!(ExportFormat::parse("olvasok"), Some(ExportFormat::Members));
        assert_eq!(ExportFormat::parse("ismeretlen"), None);
    }

    #[test]
    fn export_serialized_writes_headers_for_any_row_type() {
        let categories = vec![Category {
            prefix: "Лі".to_string(),
            name_uk: "Художня література".to_string(),
            name_hu: "Szépirodalom".to_string(),
            name_en: "Fiction".to_string(),
            sort_order: 1,
        }];
        let bytes = export_serialized(&categories).expect("export");
        let text = String::from_utf8(bytes).expect("utf8");
        assert!(text.contains("prefix"));
        assert!(text.contains("Szépirodalom"));
    }
}
