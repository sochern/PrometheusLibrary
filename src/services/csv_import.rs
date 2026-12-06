//! Robusztus CSV importáló a meglévő könyvállományhoz.
//!
//! A valós `dbo.booksukr.csv` forrás pontosan ismert hibái:
//! * elírt oszlopnév: `pegecount` (oldalszám);
//! * többsoros, idézőjelek közötti mezők (a `csv` crate kezeli);
//! * teljesen üres sorok;
//! * dupla idézőjelek a szövegben (`Київ.:"" Українськиф письменник""`);
//! * `ISBN ` / `ISNB ` / `IBSN ` előtagok és pusztán `"-"` értékek;
//! * piszkos évszámok: `"2006.-"`, `"» 2006"`, `"1994-2005"`;
//! * elírt / csonka szavak a szövegben (`міФи`, `писменник`).
//!
//! A modul a *tisztítást* (tisztán funkcionális, unit tesztekkel fedett rész)
//! és az *adatbázis-írási terv* összeállítását választja szét, ezért a
//! dry-run (előnézet) pontosan ugyanazt az eredményt adja, mint az éles import.

use std::collections::HashMap;
use std::io::Read;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::db;
use crate::error::{AppError, AppResult};
use crate::models::{BookStatus, NewBook};

/// A riportban megőrzött problémás sorok maximális száma.
const MAX_PROBLEM_ROWS: usize = 500;

/// Duplikátum-kezelési stratégia `legacy_id` / `loc` alapján.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ImportStrategy {
    /// A meglévő rekordot érintetlenül hagyja.
    #[default]
    Skip,
    /// A meglévő rekordot felülírja a CSV adataival.
    Overwrite,
}

impl ImportStrategy {
    pub fn label_key(&self) -> &'static str {
        match self {
            ImportStrategy::Skip => "strategy_skip",
            ImportStrategy::Overwrite => "strategy_overwrite",
        }
    }
}

/// Import-beállítások.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportOptions {
    pub strategy: ImportStrategy,
    /// Ha igaz, semmi nem íródik az adatbázisba.
    pub dry_run: bool,
    /// Ismeretlen kategória-előtagok automatikus felvétele.
    pub auto_create_categories: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            strategy: ImportStrategy::Skip,
            dry_run: true,
            auto_create_categories: true,
        }
    }
}

/// Évszám-parszolás eredménye.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum YearParse {
    /// Egyetlen év (`2006`, `"2006.-"`, `"» 2006"`).
    Single(i64),
    /// Évtartomány (`1994-2005`) – az évszám a kezdő év, az eredeti szöveg megmarad.
    Range { from: i64, to: i64 },
}

impl YearParse {
    pub fn year(&self) -> i64 {
        match self {
            YearParse::Single(y) => *y,
            YearParse::Range { from, .. } => *from,
        }
    }

    pub fn is_range(&self) -> bool {
        matches!(self, YearParse::Range { .. })
    }
}

/// Egy sor problémájának fajtája.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    /// Teljesen üres sor (title és loc is üres) – kihagyva.
    EmptyRow,
    /// Hiányzó könyvcím.
    MissingTitle,
    /// Értelmezhetetlen évszám.
    InvalidYear,
    /// Évtartomány (megtartva, de jelölve).
    YearRange,
    /// Hiányzó vagy ismeretlen jelzet.
    MissingLocation,
    /// Új kategória-előtag felvéve.
    UnknownCategory,
    /// Hiányzó oldalszám.
    MissingPageCount,
    /// Gyanús ISBN formátum.
    SuspiciousIsbn,
    /// Duplikátum: kihagyva.
    DuplicateSkipped,
    /// Duplikátum: felülírva.
    DuplicateOverwritten,
    /// Nyers CSV feldolgozási hiba.
    CsvError,
}

impl ProblemKind {
    /// i18n kulcs a megjelenítéshez.
    pub fn message_key(&self) -> &'static str {
        match self {
            ProblemKind::EmptyRow => "rows_skipped_empty",
            ProblemKind::MissingTitle => "warn_missing_title",
            ProblemKind::InvalidYear => "err_invalid_year",
            ProblemKind::YearRange => "err_invalid_year",
            ProblemKind::MissingLocation => "err_missing_field",
            ProblemKind::UnknownCategory => "unknown_category_added",
            ProblemKind::MissingPageCount => "err_missing_field",
            ProblemKind::SuspiciousIsbn => "err_validation",
            ProblemKind::DuplicateSkipped => "rows_duplicate",
            ProblemKind::DuplicateOverwritten => "rows_updated",
            ProblemKind::CsvError => "err_csv_parse",
        }
    }
}

/// Egy problémás / gyanús sor bejegyzése a riportban.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportRowProblem {
    /// Sorszám az adatfájlban (1 = fejléc).
    pub row_number: u64,
    pub kind: ProblemKind,
    pub title: String,
    pub location_code: String,
    /// Ember által olvasható részletek (nyers érték, eltérés).
    pub detail: String,
}

/// Import-riport (dry-run és éles futás azonos szerkezettel).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportReport {
    pub rows_read: i64,
    pub rows_imported: i64,
    pub rows_updated: i64,
    pub rows_skipped_empty: i64,
    pub rows_duplicate: i64,
    pub rows_failed: i64,
    pub categories_created: i64,
    pub strategy: ImportStrategy,
    pub dry_run: bool,
    pub problems: Vec<ImportRowProblem>,
    /// Az egyes előtagokhoz tartozó könyvek száma (megoszlás).
    pub by_category: HashMap<String, i64>,
}

impl ImportReport {
    /// Egyszerű összefoglaló a naplóhoz és a felületre.
    pub fn summary_lines(&self) -> Vec<String> {
        vec![
            format!("rows_read: {}", self.rows_read),
            format!("rows_imported: {}", self.rows_imported),
            format!("rows_updated: {}", self.rows_updated),
            format!("rows_skipped_empty: {}", self.rows_skipped_empty),
            format!("rows_duplicate: {}", self.rows_duplicate),
            format!("rows_failed: {}", self.rows_failed),
            format!("categories_created: {}", self.categories_created),
        ]
    }

    /// Problémás sorok a riportban (legfeljebb [`MAX_PROBLEM_ROWS`]).
    pub fn truncated_problems(&self) -> &[ImportRowProblem] {
        &self.problems[..self.problems.len().min(MAX_PROBLEM_ROWS)]
    }
}

/// A CSV egy nyers, még nem tisztított sora (cím-megfeleltetés után).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawRecord {
    pub row_number: u64,
    pub legacy_id: String,
    pub title: String,
    pub publisher: String,
    pub publish_date_raw: String,
    pub page_count_raw: String,
    pub illustrator: String,
    pub isbn: String,
    pub note: String,
    pub author: String,
    pub out_flag: String,
    pub da: String,
    pub location_code: String,
    pub stat: String,
    /// Nyers típusú hiba (nem parse-olható sor).
    pub parse_error: Option<String>,
}

/// Tisztított könyv-rekord, közvetlenül beszúrható.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanBook {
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
    /// Nem blokkoló jelzések (riporthoz).
    pub warnings: Vec<ProblemKind>,
}

impl CleanBook {
    /// Átalakítás a beszúráshoz használt modellre.
    pub fn to_new_book(&self) -> NewBook {
        NewBook {
            legacy_id: self.legacy_id,
            title: self.title.clone(),
            author: self.author.clone(),
            publisher: self.publisher.clone(),
            publish_year: self.publish_year,
            publish_date_raw: self.publish_date_raw.clone(),
            page_count: self.page_count,
            illustrator: self.illustrator.clone(),
            isbn: self.isbn.clone(),
            note: self.note.clone(),
            location_code: self.location_code.clone(),
            category_prefix: self.category_prefix.clone(),
            status: Some(self.status),
        }
    }

    /// Teljesen tartalom nélküli sor-e.
    ///
    /// Csak akkor igaz, ha egyetlen azonosító jellegű mező sem tartalmaz
    /// adatot (cím, jelzet, ISBN, szerző, kiadó). Az olyan sorok, amelyekben
    /// csak a `booksID` (esetleg oldalszám) van kitöltve, gyakorlatilag üresek,
    /// ezért kimaradnak; minden más sor – hiányos mezőkkel is – importálódik.
    pub fn is_blank(&self) -> bool {
        self.title.trim().is_empty()
            && self
                .location_code
                .as_deref()
                .unwrap_or("")
                .trim()
                .is_empty()
            && self.isbn.as_deref().unwrap_or("").trim().is_empty()
            && self.author.as_deref().unwrap_or("").trim().is_empty()
            && self.publisher.as_deref().unwrap_or("").trim().is_empty()
    }
}

// ---------------------------------------------------------------------------
// Fejléc-megfeleltetés
// ---------------------------------------------------------------------------

/// Kanonikus mezőnevek, amelyekre a CSV fejlécet leképezzük.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Field {
    LegacyId,
    Title,
    Publisher,
    PublishDate,
    PageCount,
    Illustrator,
    Isbn,
    Note,
    Author,
    Out,
    Da,
    Location,
    Stat,
}

impl Field {
    /// Ismert fejléc-nevek és elírásaik (normalizált alakon).
    fn from_header(name: &str) -> Option<Field> {
        let key = normalize_header(name);
        let field = match key.as_str() {
            "booksid" | "bookid" | "book_id" | "id" | "legacyid" | "legacy_id" | "номер" => {
                Field::LegacyId
            }
            "title" | "nazva" | "nazvanie" | "назва" | "cim" => Field::Title,
            "press" | "publisher" | "vydavnytstvo" | "видавництво" | "kiado" => {
                Field::Publisher
            }
            "publishdate" | "publish_date" | "date" | "year" | "rik" | "рік" | "ev" => {
                Field::PublishDate
            }
            // A valós forrásban elírt: `pegecount`
            "pegecount" | "pagecount" | "page_count" | "pages" | "storinky" | "сторінки"
            | "oldalak" => Field::PageCount,
            "illust" | "illustrator" | "illustration" | "ilustraciya" | "ілюстратор" => {
                Field::Illustrator
            }
            "isbn" | "isbn13" | "isbn10" => Field::Isbn,
            "note" | "notes" | "prymitka" | "примітка" | "megjegyzes" => Field::Note,
            "writer" | "author" | "avtor" | "автор" | "szerzo" => Field::Author,
            "out" | "vydano" | "видано" => Field::Out,
            "da" | "tak" | "так" => Field::Da,
            "loc" | "location" | "shelfmark" | "shyfr" | "шифр" | "jelzet" => Field::Location,
            "stat" | "status" | "stan" | "стан" => Field::Stat,
            _ => return None,
        };
        Some(field)
    }
}

fn normalize_header(name: &str) -> String {
    name.trim()
        .trim_matches('"')
        .trim_start_matches('\u{feff}')
        .to_ascii_lowercase()
        .replace([' ', '-', '.', '\t'], "_")
        .replace("__", "_")
        .trim_matches('_')
        .to_string()
}

// ---------------------------------------------------------------------------
// CSV beolvasás
// ---------------------------------------------------------------------------

/// CSV olvasás robusztus módon: rugalmas oszlopszám, idézőjel-kezelés,
/// többsoros mezők, elírt fejlécek, BOM és nem UTF-8 (Windows-1251) tartalom.
pub fn parse_csv_reader<R: Read>(reader: R) -> AppResult<Vec<RawRecord>> {
    let bytes = read_all(reader)?;
    let text = decode_bytes(&bytes);

    let mut csv_reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .has_headers(true)
        .from_reader(text.as_bytes());

    let headers = match csv_reader.headers() {
        Ok(h) => h.clone(),
        Err(e) => {
            return Err(AppError::bad_request("err_csv_parse")
                .with_detail(format!("a fejléc nem olvasható: {e}")))
        }
    };

    // Fejléc → oszlopindex leképezés; ismeretlen oszlopok csendesen kimaradnak.
    let mut mapping: HashMap<Field, usize> = HashMap::new();
    for (idx, name) in headers.iter().enumerate() {
        if let Some(field) = Field::from_header(name) {
            mapping.entry(field).or_insert(idx);
        }
    }

    let mut records = Vec::new();
    for (i, result) in csv_reader.records().enumerate() {
        let row_number = (i + 2) as u64; // 1 = fejléc
        match result {
            Ok(record) => {
                let get = |field: Field| -> String {
                    mapping
                        .get(&field)
                        .and_then(|idx| record.get(*idx))
                        .unwrap_or("")
                        .to_string()
                };
                records.push(RawRecord {
                    row_number,
                    legacy_id: get(Field::LegacyId),
                    title: get(Field::Title),
                    publisher: get(Field::Publisher),
                    publish_date_raw: get(Field::PublishDate),
                    page_count_raw: get(Field::PageCount),
                    illustrator: get(Field::Illustrator),
                    isbn: get(Field::Isbn),
                    note: get(Field::Note),
                    author: get(Field::Author),
                    out_flag: get(Field::Out),
                    da: get(Field::Da),
                    location_code: get(Field::Location),
                    stat: get(Field::Stat),
                    parse_error: None,
                });
            }
            Err(e) => records.push(RawRecord {
                row_number,
                parse_error: Some(e.to_string()),
                ..RawRecord::default()
            }),
        }
    }

    Ok(records)
}

fn read_all<R: Read>(mut reader: R) -> AppResult<Vec<u8>> {
    let mut buf = Vec::new();
    reader.read_to_end(&mut buf)?;
    Ok(buf)
}

/// BOM és kódolás kezelése. UTF-8-ként érvénytelen bájtok esetén
/// Windows-1251-re (cirill) vált, mert a valós forrás vegyes kódolású lehet.
fn decode_bytes(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let (decoded, _, _) = encoding_rs::WINDOWS_1251.decode(bytes);
            decoded.into_owned()
        }
    }
}

// ---------------------------------------------------------------------------
// Tisztító logika (tisztán funkcionális – unit tesztekkel fedve)
// ---------------------------------------------------------------------------

/// Szöveg tisztítása: whitespace-ek, felesleges idézőjelek (a valós forrásban
/// a kiadónevek körül lógnak), valamint a pusztán `"-"` érték.
///
/// A CSV-parser a `""` szekvenciát már escape-ként kezeli, ezért itt a
/// maradék jelölést (idézőjelek) és a nem informatív `-` értékeket szűrjük.
///
/// Visszaad `None`-t, ha a mező a tisztítás után üres.
pub fn clean_text(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_string();

    // A forrásban az idézőjelek tipográfiai zajként jelennek meg a címekben és
    // a kiadónevekben (pl. `Київ ""Дніпро""`), ezért eltávolítjuk őket.
    if s.contains('"') {
        s.retain(|c| c != '"');
    }

    s = s.trim().to_string();

    if s.is_empty() || s == "-" || s == "---" || s == "–" || s == "—" {
        return None;
    }

    Some(s)
}

/// ISBN tisztítása: `ISBN ` / `ISNB ` / `IBSN ` előtagok, idézőjelek, `"-"`.
///
/// A formátumot nem kényszerítjük: a valós forrásban előfordul hibás
/// ellenőrzőjegyű, illetve `х` (cirill) karaktert használó ISBN is.
pub fn clean_isbn(raw: &str) -> Option<String> {
    let mut s = clean_text(raw)?;

    let mut changed = true;
    while changed {
        changed = false;
        let lower = s.to_lowercase();
        for prefix in ["isbn-13", "isbn-10", "isbn", "isnb", "ibsn"] {
            if lower.starts_with(prefix) {
                s = s[prefix.len()..]
                    .trim_start_matches([':', '-', ' ', '.'])
                    .to_string();
                changed = true;
                break;
            }
        }
    }

    s = s
        .trim()
        .trim_start_matches('-')
        .trim_start_matches([':', ' ', '.'])
        .trim_matches(['(', ')', '[', ']', ',', ';', '.', ' '])
        .to_string();

    if s.is_empty() || s == "-" {
        return None;
    }

    Some(s)
}

/// Évszám kinyerése a piszkos `publishdate` mezőből.
///
/// * `"2006.-"` → `Single(2006)`
/// * `"» 2006"` → `Single(2006)`
/// * `" 2006 "` → `Single(2006)`
/// * `"1994-2005"` → `Range { from: 1994, to: 2005 }`
/// * `"б/р"`, `""`, `"-"` → `None`
pub fn parse_year(raw: &str) -> Option<YearParse> {
    let cleaned = clean_text(raw)?;
    let digits = extract_year_numbers(&cleaned);
    match digits.as_slice() {
        [] => None,
        [y] => Some(YearParse::Single(*y)),
        [a, b, ..] => {
            let (from, to) = if a <= b { (*a, *b) } else { (*b, *a) };
            if from == to {
                Some(YearParse::Single(from))
            } else {
                Some(YearParse::Range { from, to })
            }
        }
    }
}

/// Pontosan 4 jegyű évszámok kinyerése (1000–2999 tartományban).
fn extract_year_numbers(s: &str) -> Vec<i64> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let run: String = chars[start..i].iter().collect();
            if run.len() == 4 {
                if let Ok(y) = run.parse::<i64>() {
                    if (1000..=2999).contains(&y) {
                        out.push(y);
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Oldalszám tisztítása (`pegecount`): csak a vezető számjegyek számítanak.
///
/// * `"233"` → `Some(233)`
/// * `" 431 "` → `Some(431)`
/// * `"120 стр."` → `Some(120)`
/// * `"le."`, `"-"`, `""` → `None`
pub fn parse_page_count(raw: &str) -> Option<i64> {
    let cleaned = clean_text(raw)?;
    let digits: String = cleaned
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();

    if digits.is_empty() {
        return None;
    }
    let value: i64 = digits.parse().ok()?;
    if value <= 0 || value > 20_000 {
        return None;
    }
    Some(value)
}

/// Kategória-előtag kinyerése a jelzetből: `"Лі 147"` → `"Лі"`.
///
/// Ha az első token csupa szám (pl. `"147"` vagy `"1"`), nincs előtag.
pub fn extract_prefix(location: &str) -> Option<String> {
    let cleaned = clean_text(location)?;
    let first = cleaned.split_whitespace().next()?;

    if first.is_empty() || !first.chars().any(|c| c.is_alphabetic()) {
        return None;
    }
    // Csupa számjegy / írásjel → nem előtag (`"1"`, `"147"`, `"---"`).
    if first
        .chars()
        .all(|c| c.is_ascii_digit() || !c.is_alphanumeric())
    {
        return None;
    }

    Some(first.to_string())
}

/// Státusz meghatározása a `stat` / `out` mezőkből.
///
/// Nem üres, nem `0` és nem `-` érték → kölcsönözve; egyébként elérhető.
pub fn determine_status(stat: &str, out_flag: &str) -> BookStatus {
    fn is_truthy(raw: &str) -> bool {
        match clean_text(raw) {
            Some(v) => !matches!(
                v.to_lowercase().as_str(),
                "0" | "-" | "ні" | "нет" | "no" | "nem" | "false" | "відсутній"
            ),
            None => false,
        }
    }

    if is_truthy(stat) || is_truthy(out_flag) {
        BookStatus::Borrowed
    } else {
        BookStatus::Available
    }
}

/// `legacy_id` parszolása (a számjegyek kinyerésével).
pub fn parse_legacy_id(raw: &str) -> Option<i64> {
    let cleaned = clean_text(raw)?;
    let digits: String = cleaned.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

// ---------------------------------------------------------------------------
// Nyers sor → tisztított rekord
// ---------------------------------------------------------------------------

/// Egy nyers CSV sor teljes tisztítása.
///
/// Blokkoló hibát csak a CSV-parse hiba okoz; minden más jelzés a
/// `warnings` listába kerül, hogy a riport mutathassa őket.
pub fn clean_record(record: &RawRecord) -> AppResult<CleanBook> {
    if let Some(err) = &record.parse_error {
        return Err(AppError::bad_request("err_csv_parse").with_detail(err.clone()));
    }

    let title = clean_text(&record.title).unwrap_or_default();
    let location_code = clean_text(&record.location_code);
    let category_prefix = location_code.as_deref().and_then(extract_prefix);

    let year_parse = parse_year(&record.publish_date_raw);
    let publish_year = year_parse.map(|y| y.year());
    let publish_date_raw = clean_text(&record.publish_date_raw);
    let page_count = parse_page_count(&record.page_count_raw);

    let mut warnings = Vec::new();
    if title.is_empty() {
        warnings.push(ProblemKind::MissingTitle);
    }
    if title.is_empty() && location_code.is_none() {
        warnings.push(ProblemKind::EmptyRow);
    }
    match year_parse {
        Some(y) if y.is_range() => warnings.push(ProblemKind::YearRange),
        None if !record.publish_date_raw.trim().is_empty() => {
            warnings.push(ProblemKind::InvalidYear)
        }
        _ => {}
    }
    if location_code.is_none() {
        warnings.push(ProblemKind::MissingLocation);
    }
    if page_count.is_none() && !record.page_count_raw.trim().is_empty() {
        warnings.push(ProblemKind::MissingPageCount);
    }
    if let Some(isbn) = clean_isbn(&record.isbn) {
        if isbn.len() < 8 {
            warnings.push(ProblemKind::SuspiciousIsbn);
        }
    }

    Ok(CleanBook {
        legacy_id: parse_legacy_id(&record.legacy_id),
        title,
        author: clean_text(&record.author),
        publisher: clean_text(&record.publisher),
        publish_year,
        publish_date_raw,
        page_count,
        illustrator: clean_text(&record.illustrator),
        isbn: clean_isbn(&record.isbn),
        note: clean_text(&record.note),
        location_code,
        category_prefix,
        status: determine_status(&record.stat, &record.out_flag),
        warnings,
    })
}

// ---------------------------------------------------------------------------
// Import-terv és végrehajtás
// ---------------------------------------------------------------------------

struct Prepared {
    books: Vec<CleanBook>,
    report: ImportReport,
}

async fn prepare(
    pool: &SqlitePool,
    records: &[RawRecord],
    options: ImportOptions,
) -> AppResult<Prepared> {
    let mut report = ImportReport {
        rows_read: records.len() as i64,
        strategy: options.strategy,
        dry_run: options.dry_run,
        ..ImportReport::default()
    };
    let mut books = Vec::new();
    let mut known_categories: Vec<String> = db::categories::list(pool)
        .await?
        .into_iter()
        .map(|c| c.prefix)
        .collect();

    for record in records {
        let cleaned = match clean_record(record) {
            Ok(c) => c,
            Err(_) => {
                report.rows_failed += 1;
                push_problem(
                    &mut report,
                    ImportRowProblem {
                        row_number: record.row_number,
                        kind: ProblemKind::CsvError,
                        title: String::new(),
                        location_code: String::new(),
                        detail: record.parse_error.clone().unwrap_or_default(),
                    },
                );
                continue;
            }
        };

        if cleaned.is_blank() {
            report.rows_skipped_empty += 1;
            continue;
        }

        // Nem blokkoló jelzések naplózása.
        for kind in cleaned.warnings.iter().copied() {
            if kind == ProblemKind::EmptyRow {
                continue;
            }
            let detail = describe_warning(kind, &cleaned, record);
            push_problem(
                &mut report,
                ImportRowProblem {
                    row_number: record.row_number,
                    kind,
                    title: cleaned.title.clone(),
                    location_code: cleaned.location_code.clone().unwrap_or_default(),
                    detail,
                },
            );
        }

        // Ismeretlen kategória-előtag kezelése.
        if let Some(prefix) = cleaned.category_prefix.clone() {
            if !known_categories.iter().any(|k| k == &prefix) {
                if options.auto_create_categories {
                    if !options.dry_run {
                        if db::categories::ensure(pool, &prefix).await? {
                            report.categories_created += 1;
                        }
                    } else {
                        report.categories_created += 1;
                    }
                }
                known_categories.push(prefix.clone());
                push_problem(
                    &mut report,
                    ImportRowProblem {
                        row_number: record.row_number,
                        kind: ProblemKind::UnknownCategory,
                        title: cleaned.title.clone(),
                        location_code: cleaned.location_code.clone().unwrap_or_default(),
                        detail: format!("előtag: {prefix}"),
                    },
                );
            }
            *report.by_category.entry(prefix).or_insert(0) += 1;
        }

        books.push(cleaned);
    }

    Ok(Prepared { books, report })
}

fn describe_warning(kind: ProblemKind, cleaned: &CleanBook, record: &RawRecord) -> String {
    match kind {
        ProblemKind::YearRange => format!(
            "évtartomány megőrizve: {:?} → kezdő év {}",
            record.publish_date_raw,
            cleaned.publish_year.unwrap_or_default()
        ),
        ProblemKind::InvalidYear => {
            format!("nem értelmezhető évszám: {:?}", record.publish_date_raw)
        }
        ProblemKind::MissingLocation => "hiányzó jelzet (loc)".to_string(),
        ProblemKind::MissingPageCount => {
            format!("érvénytelen oldalszám: {:?}", record.page_count_raw)
        }
        ProblemKind::SuspiciousIsbn => {
            format!(
                "gyanús ISBN: {:?}",
                cleaned.isbn.clone().unwrap_or_default()
            )
        }
        ProblemKind::MissingTitle => "hiányzó cím".to_string(),
        _ => String::new(),
    }
}

/// Dry-run: a teljes import szimulációja adatbázis-írás nélkül.
///
/// A duplikátumokat a meglévő adatbázis (`legacy_id`, majd `loc`) és a
/// fájlon belüli ismétlődések alapján ismeri fel, így az előnézet pontosan
/// az éles importot tükrözi. A `rows_imported` / `rows_updated` a *tervezett*
/// műveletek számát jelenti.
pub async fn analyze(
    pool: &SqlitePool,
    records: &[RawRecord],
    options: ImportOptions,
) -> AppResult<ImportReport> {
    let options = ImportOptions {
        dry_run: true,
        ..options
    };
    let mut prepared = prepare(pool, records, options).await?;
    classify_duplicates(
        pool,
        &prepared.books,
        options.strategy,
        &mut prepared.report,
    )
    .await?;
    Ok(prepared.report)
}

/// Éles import: könyvek beszúrása / felülírása, kategóriák pótlásával.
///
/// A duplikátumokat a *terv* fázisban ismeri fel (`legacy_id`, majd `loc`
/// alapján), ezért a fájlon belüli ismétlődések is helyesen kezelődnek – a
/// dry-run ugyanazokat a számokat adja, mint az éles futás.
pub async fn execute(
    pool: &SqlitePool,
    records: &[RawRecord],
    options: ImportOptions,
) -> AppResult<ImportReport> {
    let options = ImportOptions {
        dry_run: false,
        ..options
    };
    let mut prepared = prepare(pool, records, options).await?;

    let mut to_insert: Vec<CleanBook> = Vec::new();
    let mut to_overwrite: Vec<(Option<i64>, CleanBook)> = Vec::new();
    let mut seen_legacy: std::collections::HashSet<i64> = std::collections::HashSet::new();
    let mut seen_location: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut batch_ids: HashMap<String, i64> = HashMap::new();

    for book in &prepared.books {
        // 1) Fájlon belüli ütközés (legacy_id vagy jelzet ismétlődése).
        let in_batch = book
            .legacy_id
            .map(|id| !seen_legacy.insert(id))
            .unwrap_or(false)
            || book
                .location_code
                .as_deref()
                .map(|loc| !seen_location.insert(loc.to_string()))
                .unwrap_or(false);

        // 2) Meglévő rekord az adatbázisban.
        let existing_id = find_duplicate(pool, book).await?;

        // `Some(Some(id))` = adatbázisban létező rekord,
        // `Some(None)`     = a fájlon belüli ismétlődés,
        // `None`           = új sor.
        let duplicate: Option<Option<i64>> = match existing_id {
            Some(id) => Some(Some(id)),
            None if in_batch => Some(None),
            None => None,
        };

        match duplicate {
            Some(Some(id)) => match options.strategy {
                ImportStrategy::Skip => {
                    prepared.report.rows_duplicate += 1;
                    push_problem(
                        &mut prepared.report,
                        ImportRowProblem {
                            row_number: 0,
                            kind: ProblemKind::DuplicateSkipped,
                            title: book.title.clone(),
                            location_code: book.location_code.clone().unwrap_or_default(),
                            detail: format!("meglévő rekord id = {id}"),
                        },
                    );
                }
                ImportStrategy::Overwrite => to_overwrite.push((Some(id), book.clone())),
            },
            Some(None) => {
                // Ismétlődés ugyanabban a fájlban.
                match options.strategy {
                    ImportStrategy::Skip => {
                        prepared.report.rows_duplicate += 1;
                        push_problem(
                            &mut prepared.report,
                            ImportRowProblem {
                                row_number: 0,
                                kind: ProblemKind::DuplicateSkipped,
                                title: book.title.clone(),
                                location_code: book.location_code.clone().unwrap_or_default(),
                                detail: "ismétlődő sor a fájlon belül".to_string(),
                            },
                        );
                    }
                    ImportStrategy::Overwrite => to_overwrite.push((None, book.clone())),
                }
            }
            None => to_insert.push(book.clone()),
        }
    }

    let mut tx = pool.begin().await?;

    for book in &to_insert {
        let id = db::books::insert(&mut *tx, &book.to_new_book()).await?;
        if id <= 0 {
            return Err(AppError::Internal(
                "a beszúrás nem adott vissza azonosítót".into(),
            ));
        }
        if let Some(legacy_id) = book.legacy_id {
            batch_ids.insert(format!("legacy:{legacy_id}"), id);
        }
        if let Some(location) = book.location_code.as_deref() {
            batch_ids.insert(format!("loc:{location}"), id);
        }
        prepared.report.rows_imported += 1;
    }

    // Felülírás: a fájlon belüli duplikátum esetén az előzőleg beszúrt
    // példányt írjuk felül, hogy ne maradjon felesleges másolat.
    for (existing, book) in &to_overwrite {
        let target = match existing {
            Some(id) => *id,
            None => {
                let key = book
                    .legacy_id
                    .map(|id| format!("legacy:{id}"))
                    .or_else(|| book.location_code.as_deref().map(|l| format!("loc:{l}")));
                let by_identity = key.and_then(|k| batch_ids.get(&k).copied());
                match by_identity {
                    Some(id) => id,
                    None => db::books::insert(&mut *tx, &book.to_new_book()).await?,
                }
            }
        };

        overwrite(&mut tx, target, book).await?;
        prepared.report.rows_updated += 1;
        push_problem(
            &mut prepared.report,
            ImportRowProblem {
                row_number: 0,
                kind: ProblemKind::DuplicateOverwritten,
                title: book.title.clone(),
                location_code: book.location_code.clone().unwrap_or_default(),
                detail: format!("felülírt rekord id = {target}"),
            },
        );
    }

    tx.commit().await?;

    Ok(prepared.report)
}

fn push_problem(report: &mut ImportReport, problem: ImportRowProblem) {
    if report.problems.len() < MAX_PROBLEM_ROWS {
        report.problems.push(problem);
    }
}

/// Meglévő rekord keresése: először `legacy_id`, majd `location_code` alapján.
pub async fn find_duplicate(pool: &SqlitePool, book: &CleanBook) -> AppResult<Option<i64>> {
    if let Some(legacy_id) = book.legacy_id {
        if let Some(existing) = db::books::get_by_legacy_id(pool, legacy_id).await? {
            return Ok(Some(existing.id));
        }
    }
    if let Some(location) = book.location_code.as_deref() {
        if let Some(existing) = db::books::get_by_location(pool, location).await? {
            return Ok(Some(existing.id));
        }
    }
    Ok(None)
}

async fn classify_duplicates(
    pool: &SqlitePool,
    books: &[CleanBook],
    strategy: ImportStrategy,
    report: &mut ImportReport,
) -> AppResult<()> {
    let mut seen_legacy: std::collections::HashSet<i64> = std::collections::HashSet::new();
    let mut seen_location: std::collections::HashSet<String> = std::collections::HashSet::new();

    for book in books {
        let mut duplicate_of: Option<i64> = None;

        if let Some(legacy_id) = book.legacy_id {
            if !seen_legacy.insert(legacy_id) {
                duplicate_of = Some(legacy_id);
            }
        }
        if duplicate_of.is_none() {
            if let Some(location) = book.location_code.as_deref() {
                if !seen_location.insert(location.to_string()) {
                    duplicate_of = Some(book.legacy_id.unwrap_or_default());
                }
            }
        }
        if duplicate_of.is_none() {
            duplicate_of = find_duplicate(pool, book).await?;
        }

        match (duplicate_of, strategy) {
            (Some(id), ImportStrategy::Skip) => {
                report.rows_duplicate += 1;
                if report.problems.len() < MAX_PROBLEM_ROWS {
                    report.problems.push(ImportRowProblem {
                        row_number: 0,
                        kind: ProblemKind::DuplicateSkipped,
                        title: book.title.clone(),
                        location_code: book.location_code.clone().unwrap_or_default(),
                        detail: format!("duplikátum (legacy_id/loc ütközés): {id}"),
                    });
                }
            }
            (Some(_), ImportStrategy::Overwrite) => report.rows_updated += 1,
            (None, _) => report.rows_imported += 1,
        }
    }
    Ok(())
}

/// Meglévő rekord felülírása a CSV adataival.
async fn overwrite(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    id: i64,
    book: &CleanBook,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE books SET legacy_id = ?2, title = ?3, author = ?4, publisher = ?5,
                publish_year = ?6, publish_date_raw = ?7, page_count = ?8, illustrator = ?9,
                isbn = ?10, note = ?11, location_code = ?12, category_prefix = ?13,
                status = CASE
                    WHEN EXISTS (SELECT 1 FROM loans l
                                 WHERE l.book_id = ?1 AND l.returned_at IS NULL)
                        THEN 'borrowed'
                    ELSE ?14
                END,
                updated_at = datetime('now')
         WHERE id = ?1",
    )
    .bind(id)
    .bind(book.legacy_id)
    .bind(&book.title)
    .bind(&book.author)
    .bind(&book.publisher)
    .bind(book.publish_year)
    .bind(&book.publish_date_raw)
    .bind(book.page_count)
    .bind(&book.illustrator)
    .bind(&book.isbn)
    .bind(&book.note)
    .bind(&book.location_code)
    .bind(&book.category_prefix)
    .bind(book.status.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Unit tesztek – tisztító és parszoló logika
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(legacy: &str, title: &str, loc: &str) -> RawRecord {
        RawRecord {
            row_number: 2,
            legacy_id: legacy.to_string(),
            title: title.to_string(),
            location_code: loc.to_string(),
            ..RawRecord::default()
        }
    }

    #[test]
    fn clean_text_strips_whitespace_and_quotes() {
        assert_eq!(clean_text("  Кобзар  "), Some("Кобзар".to_string()));
        assert_eq!(
            clean_text("Київ.:\"\" Українськиф письменник\"\""),
            Some("Київ.: Українськиф письменник".to_string())
        );
        assert_eq!(
            clean_text("\"Львів \"\"Галицька видавнича спілка\"\" \""),
            Some("Львів Галицька видавнича спілка".to_string())
        );
        assert_eq!(
            clean_text("Київ ат\"\"Обереги\"\"(гарвардс. б-ка)"),
            Some("Київ атОбереги(гарвардс. б-ка)".to_string())
        );
        assert_eq!(
            clean_text("Харків :\"Бізнес ІнФорм\""),
            Some("Харків :Бізнес ІнФорм".to_string())
        );
    }

    #[test]
    fn clean_text_treats_dash_as_empty() {
        for value in ["-", "---", " - ", "–", "—", "", "   "] {
            assert_eq!(clean_text(value), None, "nem lett üres: {value:?}");
        }
    }

    #[test]
    fn clean_text_preserves_meaningful_punctuation() {
        assert_eq!(
            clean_text("Чого не гоїть вогонь:роман"),
            Some("Чого не гоїть вогонь:роман".to_string())
        );
        assert_eq!(clean_text("10-12"), Some("10-12".to_string()));
    }

    #[test]
    fn clean_isbn_removes_prefixes() {
        assert_eq!(
            clean_isbn("ISBN 5-333-01240-7"),
            Some("5-333-01240-7".to_string())
        );
        assert_eq!(
            clean_isbn("ISNB 966-7162-17-6"),
            Some("966-7162-17-6".to_string())
        );
        assert_eq!(
            clean_isbn("IBSN 966-02-1887-х"),
            Some("966-02-1887-х".to_string())
        );
        assert_eq!(clean_isbn("ISBN: 0041-6061"), Some("0041-6061".to_string()));
        // A vezető kötőjel a valós forrás zajának számít.
        assert_eq!(
            clean_isbn("ISBN  -5-308-00287-8"),
            Some("5-308-00287-8".to_string())
        );
        assert_eq!(
            clean_isbn("       -966-00-116-9"),
            Some("966-00-116-9".to_string())
        );
        assert_eq!(clean_isbn("-"), None);
        assert_eq!(clean_isbn(""), None);
        assert_eq!(clean_isbn("ISBN"), None);
    }

    #[test]
    fn parse_year_handles_messy_values() {
        assert_eq!(parse_year("2006.-"), Some(YearParse::Single(2006)));
        assert_eq!(parse_year("» 2006"), Some(YearParse::Single(2006)));
        assert_eq!(parse_year(" 2006 "), Some(YearParse::Single(2006)));
        assert_eq!(parse_year("2006."), Some(YearParse::Single(2006)));
        assert_eq!(
            parse_year("1994-2005"),
            Some(YearParse::Range {
                from: 1994,
                to: 2005
            })
        );
        assert_eq!(
            parse_year("2005-1994"),
            Some(YearParse::Range {
                from: 1994,
                to: 2005
            })
        );
        assert_eq!(parse_year("-"), None);
        assert_eq!(parse_year(""), None);
        assert_eq!(parse_year("б/р"), None);
        assert_eq!(parse_year("без року"), None);
    }

    #[test]
    fn parse_year_range_keeps_start_year() {
        let parsed = parse_year("1994-2005").expect("tartomány");
        assert!(parsed.is_range());
        assert_eq!(parsed.year(), 1994);
    }

    #[test]
    fn parse_year_rejects_short_number_noise() {
        assert_eq!(parse_year("94"), None);
        assert_eq!(parse_year("12 стр."), None);
        // 3 jegyű szám nem évszám.
        assert_eq!(parse_year("560"), None);
    }

    #[test]
    fn parse_page_count_handles_messy_values() {
        assert_eq!(parse_page_count("233"), Some(233));
        assert_eq!(parse_page_count(" 431 "), Some(431));
        assert_eq!(parse_page_count("120 стр."), Some(120));
        assert_eq!(parse_page_count("le."), None);
        assert_eq!(parse_page_count("le"), None);
        assert_eq!(parse_page_count("-"), None);
        assert_eq!(parse_page_count(""), None);
        assert_eq!(parse_page_count("0"), None);
    }

    #[test]
    fn extract_prefix_splits_location() {
        assert_eq!(extract_prefix("Лі 147"), Some("Лі".to_string()));
        assert_eq!(extract_prefix("Іс 053"), Some("Іс".to_string()));
        assert_eq!(extract_prefix("Мист 12"), Some("Мист".to_string()));
        assert_eq!(extract_prefix("  Лі   147  "), Some("Лі".to_string()));
        assert_eq!(extract_prefix("147"), None);
        assert_eq!(extract_prefix("1"), None);
        assert_eq!(extract_prefix(""), None);
        assert_eq!(extract_prefix("-"), None);
    }

    #[test]
    fn determine_status_reads_stat_and_out() {
        assert_eq!(determine_status("", ""), BookStatus::Available);
        assert_eq!(determine_status("1", ""), BookStatus::Borrowed);
        assert_eq!(determine_status("", "1"), BookStatus::Borrowed);
        assert_eq!(determine_status("0", ""), BookStatus::Available);
        assert_eq!(determine_status("-", "-"), BookStatus::Available);
        assert_eq!(determine_status("---", ""), BookStatus::Available);
        assert_eq!(determine_status("ні", ""), BookStatus::Available);
    }

    #[test]
    fn clean_record_full_pipeline() {
        let record = RawRecord {
            row_number: 2,
            legacy_id: "1".to_string(),
            title: "Чого не гоїть вогонь:роман".to_string(),
            publisher: "Київ.:\"\" Українськиф письменник\"\"".to_string(),
            publish_date_raw: "1994".to_string(),
            page_count_raw: "233".to_string(),
            illustrator: "-".to_string(),
            isbn: "5-333-01240-7".to_string(),
            note: String::new(),
            author: "самчук у.о.".to_string(),
            location_code: "Лі 147".to_string(),
            stat: String::new(),
            ..RawRecord::default()
        };

        let cleaned = clean_record(&record).expect("tisztítható");
        assert_eq!(cleaned.legacy_id, Some(1));
        assert_eq!(cleaned.title, "Чого не гоїть вогонь:роман");
        assert_eq!(
            cleaned.publisher.as_deref(),
            Some("Київ.: Українськиф письменник")
        );
        assert_eq!(cleaned.publish_year, Some(1994));
        assert_eq!(cleaned.page_count, Some(233));
        assert_eq!(cleaned.illustrator, None);
        assert_eq!(cleaned.isbn.as_deref(), Some("5-333-01240-7"));
        assert_eq!(cleaned.note, None);
        assert_eq!(cleaned.category_prefix.as_deref(), Some("Лі"));
        assert_eq!(cleaned.status, BookStatus::Available);
        assert!(!cleaned.is_blank());
        assert!(cleaned.warnings.is_empty());
    }

    #[test]
    fn clean_record_flags_blank_rows() {
        let cleaned = clean_record(&raw("", "   ", "")).expect("tisztítható");
        assert!(cleaned.is_blank());
        assert!(cleaned.warnings.contains(&ProblemKind::EmptyRow));
        assert!(cleaned.warnings.contains(&ProblemKind::MissingTitle));
    }

    #[test]
    fn clean_record_keeps_row_with_only_isbn_or_author() {
        // Csak ISBN – nem üres sor, importálandó.
        let isbn_only = RawRecord {
            row_number: 3,
            legacy_id: "1113".to_string(),
            isbn: "966-7162-17-6".to_string(),
            ..RawRecord::default()
        };
        let cleaned = clean_record(&isbn_only).expect("tisztítható");
        assert!(!cleaned.is_blank());
        assert!(cleaned.warnings.contains(&ProblemKind::MissingTitle));

        // Csak szerző – szintén importálandó.
        let author_only = RawRecord {
            row_number: 4,
            legacy_id: "1118".to_string(),
            author: "Шевченко Т.Г.".to_string(),
            ..RawRecord::default()
        };
        let cleaned = clean_record(&author_only).expect("tisztítható");
        assert!(!cleaned.is_blank());
    }

    #[test]
    fn clean_record_skips_row_with_only_legacy_id() {
        // Csak a `booksID` van kitöltve – gyakorlatilag üres sor.
        let cleaned = clean_record(&raw("1113", "", "")).expect("tisztítható");
        assert!(cleaned.is_blank());
    }

    #[test]
    fn clean_record_reports_missing_page_count_and_empty_year() {
        let cleaned = clean_record(&raw("12", "Історія", "Іс 004")).expect("tisztítható");
        // Üres oldalszám-mező nem jelzés, csak a kitöltött de értelmezhetetlen.
        assert!(!cleaned.warnings.contains(&ProblemKind::MissingPageCount));
        // Üres évszám sem jelzés.
        assert!(!cleaned.warnings.contains(&ProblemKind::InvalidYear));

        let dirty = RawRecord {
            row_number: 5,
            legacy_id: "13".to_string(),
            title: "Cím".to_string(),
            publish_date_raw: "б/р".to_string(),
            page_count_raw: "le.".to_string(),
            location_code: "Лі 12".to_string(),
            ..RawRecord::default()
        };
        let cleaned = clean_record(&dirty).expect("tisztítható");
        assert!(cleaned.warnings.contains(&ProblemKind::InvalidYear));
        assert!(cleaned.warnings.contains(&ProblemKind::MissingPageCount));
        assert_eq!(cleaned.publish_year, None);
        assert_eq!(cleaned.page_count, None);
    }

    #[test]
    fn parse_csv_handles_multiline_quoted_fields_and_broken_row() {
        let csv = "\"booksID\",\"title\",\"press\",\"publishdate\",\"pegecount\",\"illust\",\
\"isbn\",\"note\",\"writer\",\"out\",\"da\",\"loc\",\"stat\"\n\
\"1\",\"Első sor\",\"Kiadó\",\"1994\",\"100\",\"-\",\"5-333-01240-7\",\"\",\"Szerző\",\"\",\"\",\"Лі 1\",\"\"\n\
\"2\",\"Több\nsoros cím\",\"Kiadó\",\"2006.-\",\"200\",\"\",\"-\",\"\",\"Szerző\",\"\",\"\",\"Іс 2\",\"1\"\n\
\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\"\n";

        let records = parse_csv_reader(csv.as_bytes()).expect("parse-olható");
        assert_eq!(records.len(), 3);

        let first = clean_record(&records[0]).expect("első");
        assert_eq!(first.title, "Első sor");
        assert_eq!(first.publish_year, Some(1994));

        let second = clean_record(&records[1]).expect("második");
        assert_eq!(second.title, "Több\nsoros cím");
        assert_eq!(second.publish_year, Some(2006));
        assert_eq!(second.status, BookStatus::Borrowed);

        let third = clean_record(&records[2]).expect("harmadik");
        assert!(third.is_blank());
    }

    #[test]
    fn parse_csv_tolerates_misspelled_header_and_missing_columns() {
        // Elírt `pegecount` és hiányzó oszlopok – rugalmas feldolgozás.
        let csv = "\"booksID\",\"title\",\"pegecount\",\"loc\"\n\
\"7\",\"Незнаному воякові\",\"431\",\"Лі 132\"\n";
        let records = parse_csv_reader(csv.as_bytes()).expect("parse-olható");
        assert_eq!(records.len(), 1);
        let cleaned = clean_record(&records[0]).expect("tisztítható");
        assert_eq!(cleaned.page_count, Some(431));
        assert_eq!(cleaned.category_prefix.as_deref(), Some("Лі"));
        assert_eq!(cleaned.publisher, None);
    }

    #[test]
    fn parse_csv_handles_blank_lines_and_extra_columns() {
        let csv = "\"booksID\",\"title\",\"loc\"\n\
\"1\",\"A\",\"Лі 1\"\n\
\n\
\"2\",\"B\",\"Лі 2\",\"extra\"\n";
        let records = parse_csv_reader(csv.as_bytes()).expect("parse-olható");
        let titles: Vec<String> = records
            .iter()
            .map(|r| clean_record(r).expect("tisztítható").title)
            .collect();
        assert!(titles.contains(&"A".to_string()));
        assert!(titles.contains(&"B".to_string()));
    }

    #[test]
    fn parse_csv_decodes_windows_1251_fallback() {
        // Érvénytelen UTF-8 szekvencia → Windows-1251 (cirill) visszaesés.
        let bytes: Vec<u8> =
            b"\"title\",\"loc\"\n\"\xCA\xEE\xE1\xE7\xE0\xF0\",\"\xCB\xB3 1\"\n".to_vec();
        let records = parse_csv_reader(bytes.as_slice()).expect("parse-olható");
        let cleaned = clean_record(&records[0]).expect("tisztítható");
        assert_eq!(cleaned.title, "Кобзар");
        assert_eq!(cleaned.category_prefix.as_deref(), Some("Лі"));
    }

    #[test]
    fn parse_csv_accepts_bom_prefixed_file() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("\"title\",\"loc\"\n\"Кобзар\",\"Лі 201\"\n".as_bytes());
        let records = parse_csv_reader(bytes.as_slice()).expect("parse-olható");
        let cleaned = clean_record(&records[0]).expect("tisztítható");
        assert_eq!(cleaned.title, "Кобзар");
        assert_eq!(cleaned.location_code.as_deref(), Some("Лі 201"));
    }

    #[test]
    fn report_summary_lists_all_counters() {
        let report = ImportReport {
            rows_read: 10,
            rows_imported: 8,
            rows_skipped_empty: 2,
            ..ImportReport::default()
        };
        let lines = report.summary_lines();
        assert_eq!(lines.len(), 7);
        assert!(lines[0].contains("10"));
        assert!(lines[1].contains("8"));
    }

    fn sample_csv() -> &'static str {
        "\"booksID\",\"title\",\"press\",\"publishdate\",\"pegecount\",\"isbn\",\"writer\",\"loc\",\"stat\"\n\
\"1\",\"Кобзар\",\"Київ \"\"Дніпро\"\"\",\"1989\",\"540\",\"-5-308-00287-8\",\"Шевченко Т.Г.\",\"Лі 201\",\"\"\n\
\"2\",\"Нова категорія\",\"Львів\",\"2006.-\",\"100\",\"ISBN 966-7162-17-6\",\"Автор\",\"Зз 5\",\"1\"\n\
\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\"\n"
    }

    #[tokio::test]
    async fn analyze_reports_plan_without_writing() {
        let pool = crate::db::connect_in_memory().await.expect("memória-db");
        let records = parse_csv_reader(sample_csv().as_bytes()).expect("parse-olható");

        let preview = analyze(&pool, &records, ImportOptions::default())
            .await
            .expect("dry-run");

        assert!(preview.dry_run);
        assert_eq!(preview.rows_read, 3);
        assert_eq!(preview.rows_imported, 2);
        assert_eq!(preview.rows_updated, 0);
        assert_eq!(preview.rows_skipped_empty, 1);
        assert_eq!(preview.categories_created, 1); // "Зз" ismeretlen
        assert_eq!(preview.by_category.get("Лі"), Some(&1));
        assert_eq!(preview.by_category.get("Зз"), Some(&1));

        // A dry-run nem írhat az adatbázisba.
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM books")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 0);
        assert_eq!(crate::db::categories::count(&pool).await.unwrap(), 22);
    }

    #[tokio::test]
    async fn execute_imports_then_skips_duplicates_then_overwrites() {
        let pool = crate::db::connect_in_memory().await.expect("memória-db");
        let records = parse_csv_reader(sample_csv().as_bytes()).expect("parse-olható");

        let report = execute(
            &pool,
            &records,
            ImportOptions {
                strategy: ImportStrategy::Skip,
                dry_run: false,
                auto_create_categories: true,
            },
        )
        .await
        .expect("import");

        assert!(!report.dry_run);
        assert_eq!(report.rows_imported, 2);
        assert_eq!(report.rows_read, 3);
        assert_eq!(report.categories_created, 1);
        assert_eq!(crate::db::categories::count(&pool).await.unwrap(), 23);

        let stored = crate::db::books::get_by_legacy_id(&pool, 1)
            .await
            .unwrap()
            .expect("Кобзар");
        assert_eq!(stored.title, "Кобзар");
        assert_eq!(stored.publish_year, Some(1989));
        assert_eq!(stored.page_count, Some(540));
        assert_eq!(stored.category_prefix.as_deref(), Some("Лі"));
        assert_eq!(stored.publisher.as_deref(), Some("Київ Дніпро"));
        assert_eq!(stored.isbn.as_deref(), Some("5-308-00287-8"));
        assert_eq!(stored.status, crate::models::BookStatus::Available);

        let borrowed = crate::db::books::get_by_legacy_id(&pool, 2)
            .await
            .unwrap()
            .expect("második");
        assert_eq!(borrowed.status, crate::models::BookStatus::Borrowed);

        // Második futás: minden duplikátum → kihagyva.
        let second = execute(
            &pool,
            &records,
            ImportOptions {
                strategy: ImportStrategy::Skip,
                dry_run: false,
                auto_create_categories: true,
            },
        )
        .await
        .expect("második import");
        assert_eq!(second.rows_imported, 0);
        assert_eq!(second.rows_duplicate, 2);

        // Harmadik futás: felülírás.
        let third = execute(
            &pool,
            &records,
            ImportOptions {
                strategy: ImportStrategy::Overwrite,
                dry_run: false,
                auto_create_categories: true,
            },
        )
        .await
        .expect("felülíró import");
        assert_eq!(third.rows_updated, 2);
        assert_eq!(third.rows_imported, 0);
    }

    #[tokio::test]
    async fn execute_handles_in_file_duplicates_without_extra_copies() {
        let pool = crate::db::connect_in_memory().await.expect("memória-db");

        // Ugyanaz a `booksID` kétszer, eltérő címmel – a második felülírja az elsőt.
        let csv = "\"booksID\",\"title\",\"loc\",\"publishdate\"\n\
\"5\",\"Első változat\",\"Лі 10\",\"1990\"\n\
\"5\",\"Második változat\",\"Лі 10\",\"1991\"\n";

        let records = parse_csv_reader(csv.as_bytes()).expect("parse-olható");

        let preview = analyze(&pool, &records, ImportOptions::default())
            .await
            .expect("dry-run");
        assert_eq!(preview.rows_read, 2);
        assert_eq!(preview.rows_imported, 1);
        assert_eq!(preview.rows_duplicate, 1);
        assert_eq!(preview.rows_updated, 0);

        let report = execute(
            &pool,
            &records,
            ImportOptions {
                strategy: ImportStrategy::Skip,
                dry_run: false,
                auto_create_categories: true,
            },
        )
        .await
        .expect("import");
        assert_eq!(report.rows_imported, 1);
        assert_eq!(report.rows_duplicate, 1);

        // Csak egyetlen példány került be.
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM books")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);

        let stored = crate::db::books::get_by_legacy_id(&pool, 5)
            .await
            .unwrap()
            .expect("könyv");
        assert_eq!(stored.title, "Első változat");

        // Felülírás esetén a fájlon belüli duplikátum felülírja az elsőt,
        // és nem keletkezik második példány.
        let pool2 = crate::db::connect_in_memory().await.expect("memória-db 2");
        let overwrite_report = execute(
            &pool2,
            &records,
            ImportOptions {
                strategy: ImportStrategy::Overwrite,
                dry_run: false,
                auto_create_categories: true,
            },
        )
        .await
        .expect("felülíró import");
        assert_eq!(overwrite_report.rows_imported, 1);
        assert_eq!(overwrite_report.rows_updated, 1);

        let (count2,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM books")
            .fetch_one(&pool2)
            .await
            .unwrap();
        assert_eq!(count2, 1);

        let stored2 = crate::db::books::get_by_legacy_id(&pool2, 5)
            .await
            .unwrap()
            .expect("könyv");
        assert_eq!(stored2.title, "Második változat");
    }

    #[tokio::test]
    async fn imports_rows_with_missing_title_but_other_data() {
        let pool = crate::db::connect_in_memory().await.expect("memória-db");

        // 1) csak ISBN + jelzet, 2) csak szerző, 3) csak booksID (kihagyva).
        let csv = "\"booksID\",\"title\",\"isbn\",\"writer\",\"loc\"\n\
\"1113\",\"\",\"966-7162-17-6\",\"\",\"Лі 300\"\n\
\"1118\",\"\",\"\",\"Шевченко Т.Г.\",\"\"\n\
\"1140\",\"\",\"\",\"\",\"\"\n";

        let records = parse_csv_reader(csv.as_bytes()).expect("parse-olható");
        let report = execute(
            &pool,
            &records,
            ImportOptions {
                dry_run: false,
                ..ImportOptions::default()
            },
        )
        .await
        .expect("import");

        assert_eq!(report.rows_read, 3);
        assert_eq!(report.rows_imported, 2);
        assert_eq!(report.rows_skipped_empty, 1);
        assert_eq!(report.rows_failed, 0);

        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM books")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 2);

        let isbn_row = crate::db::books::get_by_legacy_id(&pool, 1113)
            .await
            .unwrap()
            .expect("isbn sor");
        assert_eq!(isbn_row.title, "");
        assert_eq!(isbn_row.isbn.as_deref(), Some("966-7162-17-6"));

        let author_row = crate::db::books::get_by_legacy_id(&pool, 1118)
            .await
            .unwrap()
            .expect("szerző sor");
        assert_eq!(author_row.title, "");
        assert_eq!(author_row.author.as_deref(), Some("Шевченко Т.Г."));
    }

    #[tokio::test]
    async fn analyze_matches_execute_counts() {
        let pool = crate::db::connect_in_memory().await.expect("memória-db");
        let records = parse_csv_reader(sample_csv().as_bytes()).expect("parse-olható");

        let preview = analyze(&pool, &records, ImportOptions::default())
            .await
            .expect("dry-run");
        let actual = execute(
            &pool,
            &records,
            ImportOptions {
                dry_run: false,
                ..ImportOptions::default()
            },
        )
        .await
        .expect("import");

        assert_eq!(preview.rows_read, actual.rows_read);
        assert_eq!(preview.rows_imported, actual.rows_imported);
        assert_eq!(preview.rows_skipped_empty, actual.rows_skipped_empty);
        assert_eq!(preview.rows_updated, actual.rows_updated);
        assert_eq!(preview.categories_created, actual.categories_created);
    }
}
